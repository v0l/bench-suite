$ErrorActionPreference = 'SilentlyContinue'
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1 Name, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed, LoadPercentage
$os = Get-CimInstance Win32_OperatingSystem | Select-Object TotalVisibleMemorySize, FreePhysicalMemory, TotalVirtualMemorySize, FreeVirtualMemory
$net = Get-NetAdapter | Select-Object Name, Status, LinkSpeed, MediaType, InterfaceDescription
$ip = Get-NetIPAddress | Where-Object { $_.AddressState -eq 'Preferred' } | Select-Object InterfaceAlias, IPAddress, PrefixLength
$disks = Get-CimInstance Win32_DiskDrive | Select-Object Index, Model, Size, InterfaceType, MediaType
$vols = Get-CimInstance Win32_LogicalDisk | Select-Object DeviceID, VolumeName, Size
$parts = Get-Partition | Where-Object DriveLetter | Select-Object DiskNumber, DriveLetter
$wlan = (netsh wlan show interfaces) -join "`n"
[pscustomobject]@{ cpu = $cpu; os = $os; net = @($net); ip = @($ip); disks = @($disks); volumes = @($vols); partitions = @($parts); wlan = $wlan } | ConvertTo-Json -Depth 4 -Compress
