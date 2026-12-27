//! Reuse zone commands and codecs; only archive references are workspace edits.
use super::FileWorkspaceSession;
use crate::audit::AuditStamp;
use crate::authoring::workspace::{
    WorkspaceDoorSummary, WorkspaceMapSummary, WorkspaceQuestSummary,
};
use crate::{
    workspace::{
        ZoneReference,
        objects::ReviewedZone,
        session::{WorkspaceAction, WorkspaceReceipt, WorkspaceRequest},
    },
    zone_authoring::session::{ZoneEditSession, ZoneReceipt, ZoneRequest},
};
use forge_core::{AreaId, CommandId, ModuleId, ProjectId, bytes_sha256};

impl FileWorkspaceSession {
    #[must_use]
    pub fn zone_is_dirty(&self, area: AreaId) -> bool {
        fn reference(
            head: &crate::workspace::WorkspaceHead,
            area: AreaId,
        ) -> Option<&ZoneReference> {
            head.projects
                .iter()
                .flat_map(|p| &p.modules)
                .flat_map(|m| &m.zones)
                .find(|z| z.area_id == area)
        }
        reference(self.session.head(), area)
            != self.saved_head.as_ref().and_then(|h| reference(h, area))
    }
    pub fn read_zone(&self, area: AreaId) -> Result<ZoneEditSession, String> {
        let (project, module, reference) = self.zone_reference(area)?;
        let session =
            ZoneEditSession::from_archive_bytes(&self.objects.read(project, &reference)?)?;
        self.validate_zone_creator(module, &session)?;
        Ok(session)
    }

    /// Read effective labels without activating zones or saving any document.
    /// A changed reference invalidates its label; retained memory is bounded by
    /// the current head, independently of historical archives and managed tabs.
    pub fn zone_names(&mut self) -> Result<std::collections::BTreeMap<AreaId, String>, String> {
        self.refresh_zone_labels()?;
        Ok(self
            .zone_label_cache
            .values()
            .map(|map| (map.area_id, map.name.clone()))
            .collect())
    }

    pub(crate) fn zone_label(&self, reference: &ZoneReference) -> Option<WorkspaceMapSummary> {
        let mut label = self.zone_label_cache.get(&reference.archive_hash)?.clone();
        label.dirty = self.zone_is_dirty(reference.area_id);
        Some(label)
    }

    pub(crate) fn refresh_zone_labels(&mut self) -> Result<(), String> {
        let references: Vec<_> = self
            .session
            .head()
            .projects
            .iter()
            .flat_map(|project| {
                project
                    .modules
                    .iter()
                    .flat_map(|module| &module.zones)
                    .map(move |reference| (project.id, reference.clone()))
            })
            .collect();
        let current: std::collections::BTreeSet<_> = references
            .iter()
            .map(|(_, reference)| reference.archive_hash)
            .collect();
        self.zone_label_cache
            .retain(|hash, _| current.contains(hash));
        let mut remaining = 256 * 1024 * 1024;
        for (project, reference) in references {
            if let std::collections::btree_map::Entry::Vacant(slot) =
                self.zone_label_cache.entry(reference.archive_hash)
            {
                let bytes = self
                    .objects
                    .read_with_budget(project, &reference, remaining)?;
                remaining -= bytes.len();
                let zone = ZoneEditSession::from_archive_bytes(&bytes)?;
                let gameplay = zone.head().corrections.gameplay.as_deref();
                let player_start = gameplay
                    .and_then(|document| document.actor(document.player))
                    .map(|actor| actor.position);
                let doors = gameplay
                    .into_iter()
                    .flat_map(|document| &document.objects)
                    .filter(|object| matches!(object.kind, forge_gameplay::ObjectKind::Door { .. }))
                    .map(|door| WorkspaceDoorSummary {
                        id: door.id,
                        name: door.name.clone(),
                        position: door.position,
                    })
                    .collect();
                slot.insert(WorkspaceMapSummary {
                    area_id: reference.area_id,
                    name: zone.head().effective()?.0.name,
                    dirty: false,
                    player_start,
                    doors,
                    quests: gameplay
                        .into_iter()
                        .flat_map(|document| &document.quests)
                        .map(|quest| WorkspaceQuestSummary {
                            id: quest.id,
                            name: quest.name.clone(),
                        })
                        .collect(),
                });
            }
        }
        Ok(())
    }

    /// Produces both diffs without writing objects or changing either authority.
    pub fn preview_zone_edit(
        &self,
        area: AreaId,
        request: &ZoneRequest,
        command_id: CommandId,
    ) -> Result<(WorkspaceReceipt, ZoneReceipt), String> {
        self.preview_zone_edit_with_audit(area, request, command_id, AuditStamp::legacy())
    }

    pub fn preview_zone_edit_with_audit(
        &self,
        area: AreaId,
        request: &ZoneRequest,
        command_id: CommandId,
        audit: AuditStamp,
    ) -> Result<(WorkspaceReceipt, ZoneReceipt), String> {
        let (project_id, module_id, before) = self.zone_reference(area)?;
        let (object, zone_receipt) =
            self.edited_object(project_id, &before, request, audit.clone())?;
        let proposal = WorkspaceRequest {
            command_id,
            base_revision: self.session.head().revision,
            base_hash: self
                .session
                .head()
                .content_hash()
                .map_err(|e| e.to_string())?,
            action: WorkspaceAction::UpdateZone {
                project_id,
                module_id,
                before,
                after: object.reference().clone(),
            },
        };
        Ok((
            self.session
                .preview_with_audit(&proposal, audit)
                .map_err(|e| e.to_string())?,
            zone_receipt,
        ))
    }

    /// The exact reviewed workspace request and zone command are required together.
    /// Object publication precedes acceptance; Save remains explicit.
    pub fn apply_zone_edit(
        &mut self,
        workspace: &WorkspaceRequest,
        zone: &ZoneRequest,
    ) -> Result<(WorkspaceReceipt, ZoneReceipt), String> {
        self.apply_zone_edit_with_audit(workspace, zone, AuditStamp::legacy())
    }

    pub fn apply_zone_edit_with_audit(
        &mut self,
        workspace: &WorkspaceRequest,
        zone: &ZoneRequest,
        audit: AuditStamp,
    ) -> Result<(WorkspaceReceipt, ZoneReceipt), String> {
        let preview = self
            .session
            .preview_with_audit(workspace, audit.clone())
            .map_err(|e| e.to_string())?;
        let WorkspaceAction::UpdateZone {
            project_id,
            before,
            after,
            ..
        } = &workspace.action
        else {
            return Err("Managed zone edit requires UpdateZone".into());
        };
        let (object, zone_receipt) =
            self.edited_object(*project_id, before, zone, audit.clone())?;
        if object.reference() != after {
            return Err("Zone command differs from reviewed result".into());
        }
        if self
            .session
            .audit()
            .iter()
            .any(|r| r.request.command_id == workspace.command_id)
        {
            return Ok((preview, zone_receipt));
        }
        self.objects.publish(&object)?;
        let receipt = self
            .session
            .execute_with_audit(workspace, audit)
            .map_err(|e| e.to_string())?;
        Ok((receipt, zone_receipt))
    }

    fn edited_object(
        &self,
        project: ProjectId,
        reference: &ZoneReference,
        request: &ZoneRequest,
        audit: AuditStamp,
    ) -> Result<(ReviewedZone, ZoneReceipt), String> {
        let bytes = self.objects.read(project, reference)?;
        let mut session = ZoneEditSession::from_archive_bytes(&bytes)?;
        let receipt = session.execute_with_audit(request, audit)?;
        let (_, module, _) = self.zone_reference(reference.area_id)?;
        self.validate_zone_creator(module, &session)?;
        let passages = &self
            .session
            .head()
            .projects
            .iter()
            .flat_map(|project| &project.modules)
            .find(|entry| entry.id == module)
            .ok_or("Managed module is absent")?
            .passages;
        crate::module_package::passages::validate_area(
            passages,
            reference.area_id,
            session.head().corrections.gameplay.as_deref(),
        )?;
        let bytes = session.archive_bytes()?;
        let object = ReviewedZone::from_bytes(&bytes, bytes_sha256(&bytes))?;
        Ok((object, receipt))
    }

    fn validate_zone_creator(
        &self,
        module: ModuleId,
        session: &ZoneEditSession,
    ) -> Result<(), String> {
        if let (Some(definition), Some(gameplay)) = (
            self.module_creator(module)?,
            session.head().corrections.gameplay.as_deref(),
        ) {
            definition
                .validate_document(gameplay)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn zone_reference(
        &self,
        area: AreaId,
    ) -> Result<(ProjectId, ModuleId, ZoneReference), String> {
        for project in &self.session.head().projects {
            for module in &project.modules {
                if let Some(zone) = module.zones.iter().find(|z| z.area_id == area) {
                    return Ok((project.id, module.id, zone.clone()));
                }
            }
        }
        Err("Zone is not a current member of this workspace".into())
    }
}
