param([string]$GameDir = '', [string]$OutputDir = '')
$ErrorActionPreference = 'Stop'
if (-not $GameDir) { $GameDir = $PSScriptRoot }
if (-not (Test-Path -LiteralPath (Join-Path $GameDir 'reverse1999_Data'))) {
    $GameDir = (Read-Host 'Paste the folder containing reverse1999.exe').Trim('"')
}
$GameDir = (Resolve-Path -LiteralPath $GameDir).Path
$resource = Join-Path $GameDir 'reverse1999_Data/StreamingAssets/PersistentRoot'
if (-not (Test-Path -LiteralPath (Join-Path $resource 'configs'))) {
    throw 'Client configs directory was not found.'
}
if (-not $OutputDir) { $OutputDir = $PSScriptRoot }
$OutputDir = (Resolve-Path -LiteralPath $OutputDir).Path
$stamp = [DateTime]::Now.ToString('yyyyMMdd-HHmmss') + '-' + [Guid]::NewGuid().ToString('N').Substring(0,6)
$work = Join-Path $OutputDir ('mane-client-audit-' + $stamp)
[void][IO.Directory]::CreateDirectory($work)
$errors = [Collections.Generic.List[string]]::new()
$inventory = [Collections.Generic.List[object]]::new()
$foundTables = [Collections.Generic.List[string]]::new()
$utf8 = [Text.UTF8Encoding]::new($false)
$wanted = @('character','character_destiny_facets_consume','character_battle_tag','activity128_expand_bond')
function Read-Config([string]$Path) {
    $bytes = [IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -le 48 -or ($bytes.Length - 48) % 16 -ne 0) {
        throw 'Unexpected encrypted config layout'
    }
    $aes = [Security.Cryptography.Aes]::Create()
    try {
        $aes.Key = [Text.Encoding]::ASCII.GetBytes('@_#*&Reverse2806                ')
        $aes.IV = [Text.Encoding]::ASCII.GetBytes('!_#@2022_Skyfly)')
        $aes.Mode = [Security.Cryptography.CipherMode]::CBC
        $aes.Padding = [Security.Cryptography.PaddingMode]::PKCS7
        $decryptor = $aes.CreateDecryptor()
        try {
            $plain = $decryptor.TransformFinalBlock($bytes,48,$bytes.Length-48)
            return [Text.Encoding]::UTF8.GetString($plain)
        } finally { $decryptor.Dispose() }
    } finally { $aes.Dispose() }
}
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.IO.Compression;
using System.Text;
using System.Collections.Generic;
public static class ManeLuaExport {
    static readonly string[] Need = {
        "getHeroBattleTag", "getExpandBondCosByActId",
        "V3a9_BossRushExpandBond", "V3a9_BossRush_ExpandBondsGrid",
        "V3a9_BossRush_HeroExpandBondsItem", "activity128_expand_bond",
        "character_destiny_facets_consume", "configs.character"
    };
    public static string[] Extract(string source, string output) {
        byte[] data = File.ReadAllBytes(source);
        if (data.Length < 48) throw new InvalidDataException("Lua package is too short.");
        int pos = 48, count = 0;
        var selected = new List<string>();
        Directory.CreateDirectory(output);
        while (pos < data.Length) {
            int tagLen = 0, shifts = 0;
            byte next;
            do {
                if (pos >= data.Length || shifts++ > 4) throw new InvalidDataException("Invalid Lua tag.");
                next = data[pos++];
                tagLen = checked((tagLen << 7) | (next & 127));
            } while ((next & 128) != 0);
            if (tagLen < 1 || tagLen > 512 || pos + tagLen + 4 > data.Length)
                throw new InvalidDataException("Invalid Lua record bounds.");
            byte[] tag = new byte[tagLen];
            Buffer.BlockCopy(data, pos, tag, 0, tagLen); pos += tagLen;
            uint size = BitConverter.ToUInt32(data, pos); pos += 4;
            if (size == 0 || size > 32*1024*1024 || size > data.Length-pos)
                throw new InvalidDataException("Invalid Lua record length.");
            byte[] compressed = new byte[(int)size];
            for (int i=0; i<compressed.Length; i++) compressed[i]=(byte)(data[pos+i]^tag[i%tagLen]);
            pos += compressed.Length; count++;
            byte[] decoded;
            using (var input = new MemoryStream(compressed))
            using (var gzip = new GZipStream(input, CompressionMode.Decompress))
            using (var decodedStream = new MemoryStream()) {
                var buffer = new byte[8192]; int n;
                while ((n=gzip.Read(buffer,0,buffer.Length))>0) {
                    if (decodedStream.Length+n > 32*1024*1024) throw new InvalidDataException("Lua module is too large.");
                    decodedStream.Write(buffer,0,n);
                }
                decoded=decodedStream.ToArray();
            }
            string text = Encoding.UTF8.GetString(decoded);
            bool wanted = false;
            foreach(string word in Need) if(text.IndexOf(word, StringComparison.Ordinal)>=0) {wanted=true;break;}
            if (wanted) {
                string file = count.ToString("D5") + ".luao";
                File.WriteAllBytes(Path.Combine(output,file), decoded);
                selected.Add(file + " | " + Encoding.UTF8.GetString(tag));
            }
        }
        return selected.ToArray();
    }
}
'@
foreach ($file in Get-ChildItem -LiteralPath (Join-Path $resource 'configs') -Filter 'datacfg_*.dat' -File) {
    Write-Host ('Reading ' + $file.Name)
    $inventory.Add([pscustomobject]@{file=$file.FullName;bytes=$file.Length;modified=$file.LastWriteTimeUtc.ToString('o')})
    try {
        $pack = Read-Config $file.FullName | ConvertFrom-Json
        foreach ($table in $wanted) {
            $property = $pack.PSObject.Properties['json_' + $table]
            if ($null -ne $property) {
                [IO.File]::WriteAllText((Join-Path $work ($table + '.raw.json')), [string]$property.Value, $utf8)
                $foundTables.Add($table + ' in ' + $file.Name)
            }
        }
    } catch { $errors.Add($file.Name + ': ' + $_.Exception.Message) }
}
$luaDir = Join-Path $resource 'luabytes'
if (Test-Path -LiteralPath $luaDir) {
    foreach ($file in Get-ChildItem -LiteralPath $luaDir -Filter '*.dat' -File) {
        Write-Host ('Reading Lua package ' + $file.Name)
        $inventory.Add([pscustomobject]@{file=$file.FullName;bytes=$file.Length;modified=$file.LastWriteTimeUtc.ToString('o')})
        try {
            $dest=Join-Path $work ('lua-' + $file.BaseName)
            $selected=[ManeLuaExport]::Extract($file.FullName,$dest)
            [IO.File]::WriteAllLines((Join-Path $dest 'index.txt'),$selected,$utf8)
        } catch { $errors.Add($file.Name + ': ' + $_.Exception.Message) }
    }
}
$versionPath=Join-Path $GameDir 'reverse1999_version.ini'
$version=if(Test-Path -LiteralPath $versionPath){[IO.File]::ReadAllText($versionPath)}else{''}
$report=[ordered]@{
    gameDir=$GameDir; versionIni=$version; resourceDirectory=$resource
    tables=@($foundTables); inputs=@($inventory); errors=@($errors)
    mode='Read-only export of relevant client data and Lua modules'
}
[IO.File]::WriteAllText((Join-Path $work 'report.json'),($report | ConvertTo-Json -Depth 6),$utf8)
$zip=$work+'.zip'
[IO.Compression.ZipFile]::CreateFromDirectory($work,$zip)
Write-Host ('Created: ' + $zip)
if ($errors.Count) { Write-Host ('Some files could not be read; the report contains ' + $errors.Count + ' error(s).') }
Write-Host 'Upload this ZIP to the current conversation.'
