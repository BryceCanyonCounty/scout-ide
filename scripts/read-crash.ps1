<#
.SYNOPSIS
Reads the backtrace in a Scout IDE crash record.

.DESCRIPTION
An installed Scout IDE has no symbol file, so its crash record lists each frame as
`scout-ide.exe+0x<offset>`. This script looks those offsets up in the scout_ide.pdb of the same
version (from that release's scout-ide-<version>-symbols.zip) and prints the function, file and
line of each one. It uses dbghelp.dll, which comes with Windows.

.PARAMETER Pdb
The scout_ide.pdb of the version that crashed.

.PARAMETER Log
The log with the crash record. Defaults to this computer's Scout IDE log. Reads the last crash
record in the file.

.EXAMPLE
.\scripts\read-crash.ps1 -Pdb .\scout_ide.pdb -Log .\scout-ide.log
#>
param(
  [Parameter(Mandatory = $true)] [string]$Pdb,
  [string]$Log = (Join-Path $env:LOCALAPPDATA 'scout-ide\logs\scout-ide.log')
)
$ErrorActionPreference = 'Stop'

$lines = Get-Content -LiteralPath $Log
$start = -1
for ($i = $lines.Count - 1; $i -ge 0; $i--) {
  if ($lines[$i] -match 'ERROR \[crash\]') { $start = $i; break }
}
if ($start -lt 0) { throw "There is no crash record in $Log." }

$frames = @()
for ($i = $start + 1; $i -lt $lines.Count; $i++) {
  # The next log line starts with a date: the record ends there.
  if ($lines[$i] -match '^\d{4}-\d{2}-\d{2} ') { break }
  if ($lines[$i] -match '^\s*(\d+): (\S+)\+0x([0-9a-fA-F]+)\s*$') {
    $frames += [pscustomobject]@{ Index = $Matches[1]; Module = $Matches[2]; Offset = [Convert]::ToUInt64($Matches[3], 16) }
  }
}
Write-Output $lines[$start]
if (-not $frames) {
  Write-Output 'This record has no module+offset frames; its backtrace already has names.'
  return
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class ScoutCrashSymbols {
  [DllImport("dbghelp.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool SymInitializeW(IntPtr process, string searchPath, bool invade);
  [DllImport("dbghelp.dll")]
  static extern uint SymSetOptions(uint options);
  [DllImport("dbghelp.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern ulong SymLoadModuleExW(IntPtr process, IntPtr file, string image, string module, ulong baseOfDll, uint dllSize, IntPtr data, uint flags);
  [DllImport("dbghelp.dll", SetLastError = true)]
  static extern bool SymFromAddrW(IntPtr process, ulong address, out ulong displacement, IntPtr symbol);
  [DllImport("dbghelp.dll", SetLastError = true)]
  static extern bool SymGetLineFromAddrW64(IntPtr process, ulong address, out uint displacement, ref LineInfo line);
  [DllImport("dbghelp.dll")]
  static extern bool SymCleanup(IntPtr process);

  [StructLayout(LayoutKind.Sequential)]
  struct LineInfo { public uint SizeOfStruct; public IntPtr Key; public uint LineNumber; public IntPtr FileName; public ulong Address; }

  const ulong Base = 0x140000000;
  static readonly IntPtr Process = new IntPtr(0x5c0de);

  public static void Load(string pdb) {
    SymSetOptions(0x2 | 0x10 | 0x200); // undecorated names, line numbers, no error pop-ups
    if (!SymInitializeW(Process, null, false)) throw new Exception("dbghelp did not start: " + Marshal.GetLastWin32Error());
    if (SymLoadModuleExW(Process, IntPtr.Zero, pdb, "scout_ide", Base, 0x20000000, IntPtr.Zero, 0) == 0)
      throw new Exception("dbghelp could not load " + pdb + ": " + Marshal.GetLastWin32Error());
  }

  // The offsets are return addresses, so the byte before each one is inside the call it made.
  public static string Describe(ulong offset) {
    ulong address = Base + offset - 1;
    IntPtr info = Marshal.AllocHGlobal(88 + 2048);
    try {
      for (int i = 0; i < 88 + 2048; i++) Marshal.WriteByte(info, i, 0);
      Marshal.WriteInt32(info, 0, 88);      // SYMBOL_INFOW.SizeOfStruct
      Marshal.WriteInt32(info, 80, 1024);   // SYMBOL_INFOW.MaxNameLen
      ulong displacement;
      string name = SymFromAddrW(Process, address, out displacement, info)
        ? Marshal.PtrToStringUni(new IntPtr(info.ToInt64() + 84), Marshal.ReadInt32(info, 76))
        : "(no symbol)";
      LineInfo line = new LineInfo();
      line.SizeOfStruct = (uint)Marshal.SizeOf(typeof(LineInfo));
      uint lineDisplacement;
      if (SymGetLineFromAddrW64(Process, address, out lineDisplacement, ref line))
        return name + "  (" + Marshal.PtrToStringUni(line.FileName) + ":" + line.LineNumber + ")";
      return name;
    } finally {
      Marshal.FreeHGlobal(info);
    }
  }

  public static void Unload() { SymCleanup(Process); }
}
'@

[ScoutCrashSymbols]::Load((Resolve-Path -LiteralPath $Pdb).Path)
try {
  foreach ($f in $frames) {
    if ($f.Module -ieq 'scout-ide.exe') {
      Write-Output ('{0,4}: {1}' -f $f.Index, [ScoutCrashSymbols]::Describe($f.Offset))
    } else {
      Write-Output ('{0,4}: {1}+0x{2:x}' -f $f.Index, $f.Module, $f.Offset)
    }
  }
} finally {
  [ScoutCrashSymbols]::Unload()
}
