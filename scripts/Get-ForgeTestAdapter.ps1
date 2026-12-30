#requires -Version 7.0
<#
.SYNOPSIS
    Prépare les paramètres d'un essai graphique isolé sur le poste Radeon de Forge.
.DESCRIPTION
    Réinterroge DXGI après chaque redémarrage. N'écrit aucun réglage utilisateur.
    Le JSON est destiné au pilote de test, qui applique ces options à ses seuls
    enfants et contrôle le périphérique réellement créé dans l'application.
#>
[CmdletBinding()]
param(
    [ValidateSet('Both', 'WebView2', 'Vulkan')]
    [string]$Backend = 'Both'
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows) { throw 'DXGI requiert Windows.' }

if (-not ('ForgeTestDxgi' -as [type])) {
# DXGI énumère uniquement les descriptions et LUID, sans créer de fenêtre ou de device GPU.
Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public static class ForgeTestDxgi {
    [StructLayout(LayoutKind.Sequential)] public struct Luid { public uint Low; public int High; }
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Desc {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string Name;
        public uint Vendor, Device, Subsystem, Revision;
        public UIntPtr DedicatedVideo, DedicatedSystem, SharedSystem;
        public Luid AdapterLuid;
        public uint Flags;
    }
    [ComImport, Guid("770aae78-f26f-4dba-a829-253c83d1b387"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IFactory1 {
        [PreserveSig] int SetPrivateData(); [PreserveSig] int SetPrivateDataInterface();
        [PreserveSig] int GetPrivateData(); [PreserveSig] int GetParent();
        [PreserveSig] int EnumAdapters(); [PreserveSig] int MakeWindowAssociation();
        [PreserveSig] int GetWindowAssociation(); [PreserveSig] int CreateSwapChain();
        [PreserveSig] int CreateSoftwareAdapter();
        [PreserveSig] int EnumAdapters1(uint index, out IAdapter1 adapter);
        [PreserveSig] int IsCurrent();
    }
    [ComImport, Guid("29038f61-3839-4626-91fd-086879011a05"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IAdapter1 {
        [PreserveSig] int SetPrivateData(); [PreserveSig] int SetPrivateDataInterface();
        [PreserveSig] int GetPrivateData(); [PreserveSig] int GetParent();
        [PreserveSig] int EnumOutputs(); [PreserveSig] int GetDesc();
        [PreserveSig] int CheckInterfaceSupport(); [PreserveSig] int GetDesc1(out Desc desc);
    }
    [DllImport("dxgi.dll", ExactSpelling=true)] static extern int CreateDXGIFactory1(ref Guid iid, out IFactory1 factory);
    public static Desc[] Adapters() {
        Guid iid = new Guid("770aae78-f26f-4dba-a829-253c83d1b387"); IFactory1 factory;
        Marshal.ThrowExceptionForHR(CreateDXGIFactory1(ref iid, out factory));
        var result = new List<Desc>();
        try { for(uint i=0;i<64;i++) {
            IAdapter1 adapter; int hr=factory.EnumAdapters1(i,out adapter);
            if (hr == unchecked((int)0x887A0002)) break;
            Marshal.ThrowExceptionForHR(hr);
            try { Desc d; Marshal.ThrowExceptionForHR(adapter.GetDesc1(out d)); result.Add(d); }
            finally { Marshal.ReleaseComObject(adapter); }
        }} finally { Marshal.ReleaseComObject(factory); }
        return result.ToArray();
    }
}
'@
}

# Un même identifiant PCI peut désigner plusieurs exemplaires. Refuser toute ambiguïté.
$rx = @([ForgeTestDxgi]::Adapters() | Where-Object {
    -not ($_.Flags -band 2) -and $_.Vendor -eq 0x1002 -and $_.Device -eq 0x747E -and
    $_.Name.Trim() -eq 'AMD Radeon RX 7800 XT'
})
if ($rx.Count -ne 1) { throw "Radeon RX 7800 XT matérielle unique requise. Détectées $($rx.Count)." }
$card = $rx[0]
$luid = '{0},{1}' -f $card.AdapterLuid.High, $card.AdapterLuid.Low
$profile = [ordered]@{
    name = $card.Name.Trim()
    vendor = '{0:X4}' -f $card.Vendor
    device = '{0:X4}' -f $card.Device
    luid = $luid
}
if ($Backend -ne 'Vulkan') { $profile.webview2Argument = "--use-adapter-luid=$luid" }
if ($Backend -ne 'WebView2') {
    $native = [ordered]@{
        WGPU_BACKEND = 'vulkan'
        WGPU_ADAPTER_NAME = $profile.name
        WGPU_FORCE_FALLBACK_ADAPTER = '0'
        VK_LOADER_DRIVERS_SELECT = '*amd*'
    }
    # Bevy peut chercher un autre adaptateur si le nom demandé est absent.
    # Contrôler le chargeur Vulkan séparément, sans changer l'environnement de l'appelant.
    $start = [System.Diagnostics.ProcessStartInfo]::new()
    $start.FileName = (Get-Command vulkaninfo.exe -CommandType Application | Select-Object -First 1).Source
    $start.ArgumentList.Add('--summary')
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    foreach ($pair in $native.GetEnumerator()) { $start.Environment[$pair.Key] = $pair.Value }
    $probe = [System.Diagnostics.Process]::Start($start)
    try {
        $stdout = $probe.StandardOutput.ReadToEndAsync()
        $stderr = $probe.StandardError.ReadToEndAsync()
        if (-not $probe.WaitForExit(30000)) {
            $probe.Kill()
            $probe.WaitForExit()
            throw 'Délai de réponse de vulkaninfo dépassé.'
        }
        if ($probe.ExitCode -ne 0) { throw "Échec de vulkaninfo. $($stderr.Result)" }
        $devices = [regex]::Matches($stdout.Result, '(?m)^\s*deviceName\s*=\s*(.+)$')
        if ($devices.Count -ne 1 -or $devices[0].Groups[1].Value.Trim() -ne $profile.name -or
            $stdout.Result -notmatch '(?m)^\s*deviceType\s*=\s*PHYSICAL_DEVICE_TYPE_DISCRETE_GPU\s*$' -or
            $stdout.Result -notmatch '(?m)^\s*vendorID\s*=\s*0x1002\s*$' -or
            $stdout.Result -notmatch '(?m)^\s*deviceID\s*=\s*0x747[eE]\s*$') {
            throw 'Le chargeur Vulkan ne présente pas uniquement la RX 7800 XT attendue.'
        }
    } finally { $probe.Dispose() }
    $profile.nativeEnvironment = $native
}
$profile | ConvertTo-Json -Compress -Depth 3
