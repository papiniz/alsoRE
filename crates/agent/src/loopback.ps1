param([string]$Address, [string]$Mac, [string]$Result)
$ErrorActionPreference = 'Stop'
$code = @'
using System; using System.Runtime.InteropServices;
public static class Adapter {
  [StructLayout(LayoutKind.Sequential)] public struct DEVINFO { public int cbSize; public Guid ClassGuid; public int DevInst; public IntPtr Reserved; }
  [DllImport("setupapi.dll", SetLastError=true)] static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid g, IntPtr hwnd);
  [DllImport("setupapi.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool SetupDiCreateDeviceInfo(IntPtr set, string name, ref Guid g, string desc, IntPtr hwnd, int flags, ref DEVINFO data);
  [DllImport("setupapi.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool SetupDiSetDeviceRegistryProperty(IntPtr set, ref DEVINFO data, int prop, byte[] buf, int size);
  [DllImport("setupapi.dll", SetLastError=true)] static extern bool SetupDiCallClassInstaller(int fn, IntPtr set, ref DEVINFO data);
  [DllImport("newdev.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool UpdateDriverForPlugAndPlayDevices(IntPtr hwnd, string hwid, string inf, int flags, out bool reboot);
  public static bool Install(string inf) {
    Guid net = new Guid("4d36e972-e325-11ce-bfc1-08002be10318");
    IntPtr set = SetupDiCreateDeviceInfoList(ref net, IntPtr.Zero);
    DEVINFO d = new DEVINFO(); d.cbSize = Marshal.SizeOf(typeof(DEVINFO));
    byte[] id = System.Text.Encoding.Unicode.GetBytes("*MSLOOP\0\0");
    bool reboot;
    return SetupDiCreateDeviceInfo(set, "Net", ref net, null, IntPtr.Zero, 1, ref d)
      && SetupDiSetDeviceRegistryProperty(set, ref d, 1, id, id.Length)
      && SetupDiCallClassInstaller(0x19, set, ref d)
      && UpdateDriverForPlugAndPlayDevices(IntPtr.Zero, "*MSLOOP", inf, 1, out reboot);
  }
}
'@
Add-Type -TypeDefinition $code
if (-not [Adapter]::Install("$env:windir\INF\netloop.inf")) { throw 'the loopback adapter could not be installed' }
$adapter = $null
foreach ($try in 1..20) {
  $adapter = Get-NetAdapter | Where-Object InterfaceDescription -like '*Loopback*' | Select-Object -First 1
  if ($adapter) { break }
  Start-Sleep -Milliseconds 500
}
if ($Mac) { try { Set-NetAdapter -Name $adapter.Name -MacAddress $Mac -Confirm:$false; Start-Sleep 2 } catch {} }
New-NetIPAddress -InterfaceIndex $adapter.ifIndex -IPAddress $Address -PrefixLength 24 -DefaultGateway ($Address -replace '\d+$', '1') | Out-Null
Set-DnsClientServerAddress -InterfaceIndex $adapter.ifIndex -ServerAddresses $Address
Clear-DnsClientCache
Set-Content -Path $Result -Value $adapter.ifIndex -Encoding Ascii
