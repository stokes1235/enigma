param([string]$ConfigPath='')
$ErrorActionPreference='Stop'
if (-not $ConfigPath) { $ConfigPath=Join-Path $PSScriptRoot 'config.toml' }
$ConfigPath=(Resolve-Path -LiteralPath $ConfigPath).Path
$original=[IO.File]::ReadAllText($ConfigPath)
$replacement=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'weekwalk-v2-current.toml')).Trim()
$nl=[string][char]13+[char]10
$headers=[regex]::Matches($original,'(?m)^[ \t]*\[\[?([A-Za-z0-9_.]+)\]\]?[ \t]*(?:#.*)?\r?$')
$result=[Text.StringBuilder]::new()
$inserted=$false
if($headers.Count -eq 0){throw 'No TOML sections found; configuration was not changed.'}
[void]$result.Append($original.Substring(0,$headers[0].Index))
for($i=0;$i -lt $headers.Count;$i++){
    $header=$headers[$i]
    $end=if($i+1 -lt $headers.Count){$headers[$i+1].Index}else{$original.Length}
    $name=$header.Groups[1].Value
    if($name -eq 'weekwalk_v2' -or $name.StartsWith('weekwalk_v2.')){
        if(-not $inserted){[void]$result.Append($replacement+$nl+$nl);$inserted=$true}
    }else{[void]$result.Append($original.Substring($header.Index,$end-$header.Index))}
}
if(-not $inserted){[void]$result.Append($nl+$replacement+$nl)}
$updated=$result.ToString()
if($updated -eq $original){Write-Host 'Current waking-dream schedule is already installed.';exit 0}
$backup=$ConfigPath+'.before-weekwalk-'+[DateTime]::Now.ToString('yyyyMMdd-HHmmss')+'-'+[Guid]::NewGuid().ToString('N').Substring(0,6)+'.bak'
[IO.File]::Copy($ConfigPath,$backup,$false)
[IO.File]::WriteAllText($ConfigPath,$updated,[Text.UTF8Encoding]::new($false))
Write-Host ('Updated only weekwalk_v2. Backup: '+$backup)
Write-Host 'Period 22: layers 1073-1076. Restart gameserver.exe to load it.'
