import unittest
from publish_multi_overlay_alias_retargets import allowed_cyber_prefabs, allowed_haunted_prefabs, allowed_haunted_roof_prefab, allowed_rural_toplight_material, allowed_rural_lamp02_material


class CyberPrefabScopeTests(unittest.TestCase):
    def test_rural_lamp02_scope_accepts_only_audited_material(self):
        owner='candidates/hivemind/rural-town-hdrp-lamp02-assembly-v1'
        row={'old':owner+'/sources/material-0.mat',
             'retained':'originals/unity-purchased/hivemind/source-support-v1/modular-rural-town-material-dependencies-v1/URP/Assets/HIVEMIND/RuralTown/URP/Art/Materials/Instances/M_Lamp_02.mat'}
        self.assertTrue(allowed_rural_lamp02_material(owner,[row]))
        row['old']=row['old'].replace('material-0','material-1')
        self.assertFalse(allowed_rural_lamp02_material(owner,[row]))
    def test_rural_toplight_scope_accepts_only_audited_material(self):
        owner='candidates/hivemind/rural-town-hdrp-toplight-assembly-v1'
        row={'old':owner+'/sources/material-1.mat',
             'retained':'originals/unity-purchased/hivemind/source-support-v1/modular-rural-town-material-dependencies-v1/URP/Assets/HIVEMIND/RuralTown/URP/Art/Materials/Instances/M_TopLight.mat'}
        self.assertTrue(allowed_rural_toplight_material(owner,[row]))
        self.assertFalse(allowed_rural_toplight_material(owner,[row,row]))
        row['retained']=row['retained'].replace('M_TopLight','other')
        self.assertFalse(allowed_rural_toplight_material(owner,[row]))
    def test_roof_scope_accepts_only_the_audited_pair(self):
        owner='candidates/hivemind/haunted-village-roof-b01-reserved-v1'
        row={'old':owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/SM_Roof_Cut_Mirror.prefab',
             'retained':'originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/SM_Roof_Cut_Mirror.prefab'}
        self.assertTrue(allowed_haunted_roof_prefab(owner,[row]))
        self.assertFalse(allowed_haunted_roof_prefab(owner,[row,row]))
        row['retained']=row['retained'].replace('SM_Roof_Cut_Mirror','other')
        self.assertFalse(allowed_haunted_roof_prefab(owner,[row]))
    def test_haunted_scope_requires_exact_owner_and_safe_originals(self):
        owner='candidates/hivemind/haunted-village-beech-small-b02-reserved-v1'
        row={'old':owner+'/sources/Assets/Hivemind/HauntedVillage/URP/Art/Prefabs/SM_EuropeanBeech_XS_02.prefab',
             'retained':'originals/hv427-v1/Assets/Hivemind/HauntedVillage/HDRP (Default)/Art/Prefabs/SM_EuropeanBeech_XS_02.prefab'}
        rows=[dict(row),dict(row)];self.assertTrue(allowed_haunted_prefabs(owner,rows))
        self.assertFalse(allowed_haunted_prefabs(owner,rows[:1]))
        rows[0]['retained']=rows[0]['retained'].replace('/Art/Prefabs/','/Art/../Prefabs/')
        self.assertFalse(allowed_haunted_prefabs(owner,rows))
    def test_scope_rejects_other_roots_extensions_and_parent_traversal(self):
        owner='normalized/hivemind/cyberpunk-city-hdrp-s-basictextured-exact11-v1'
        row={'old':owner+'/source/Assets/HIVEMIND/CyberpunkCity/HDRP(Default)/Art/Prefabs/a.prefab',
             'retained':'originals/unity-purchased/hivemind/source/a.prefab'}
        rows=[dict(row) for _ in range(3)]
        self.assertTrue(allowed_cyber_prefabs(owner,rows))
        self.assertFalse(allowed_cyber_prefabs(owner,rows[:2]))
        self.assertFalse(allowed_cyber_prefabs(owner+'-other',rows))
        rows[0]['retained']='originals/unity-purchased/hivemind/../other/a.prefab'
        self.assertFalse(allowed_cyber_prefabs(owner,rows))


if __name__=='__main__':unittest.main()
