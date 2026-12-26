# Prova no próprio PC, sem aparecer nada: abre a compilação de teste do winshell e quatro programas dele em uma área de trabalho separada do
# Windows, com preferências só dela, muda o jeito e o espaço ao vivo e confere onde cada janela ficou. Suas janelas e escolhas não são tocadas.
param([string]$Bin = "$PSScriptRoot/../../target/base/debug")
$ErrorActionPreference = 'Stop'
$Bin = (Resolve-Path $Bin).Path
$pasta = Join-Path ([IO.Path]::GetTempPath()) "winshell-prova-$PID"; New-Item -ItemType Directory $pasta | Out-Null
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class P {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, D, B; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct SI { public int cb; public string a, desk, t; public int x, y, w, h, cx, cy, f, fl; public short sw, r2; public IntPtr r3, i, o, e; }
  [StructLayout(LayoutKind.Sequential)] struct PI { public IntPtr p, t; public int pid, tid; }
  delegate bool F(IntPtr h, IntPtr l);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr CreateDesktopW(string n, IntPtr d, IntPtr m, int f, uint a, IntPtr s);
  [DllImport("user32")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("user32")] static extern bool SetThreadDesktop(IntPtr d);
  [DllImport("user32")] static extern bool EnumDesktopWindows(IntPtr d, F f, IntPtr l);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern IntPtr SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder b, int n);
  [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern uint RegisterWindowMessageW(string s);
  [DllImport("user32")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("kernel32", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateProcessW(string a, StringBuilder c, IntPtr p, IntPtr t, bool i, int f, IntPtr e, string d, ref SI s, out PI o);
  [DllImport("advapi32", CharSet = CharSet.Unicode)] static extern int RegLoadAppKeyW(string f, out IntPtr k, int a, int o, int r);
  [DllImport("advapi32", CharSet = CharSet.Unicode)] static extern int RegCreateKeyExW(IntPtr k, string s, int r, string c, int o, int a, IntPtr x, out IntPtr n, IntPtr d);
  [DllImport("advapi32", CharSet = CharSet.Unicode)] static extern int RegSetValueExW(IntPtr k, string n, int r, int t, ref int v, int c);
  [DllImport("advapi32")] static extern int RegCloseKey(IntPtr k);
  static IntPtr mesa, chave;
  public static void Abrir(string arquivo) {
    SetProcessDpiAwarenessContext((IntPtr)(-4));
    mesa = CreateDesktopW("winshell-prova", IntPtr.Zero, IntPtr.Zero, 0, 0x1FF, IntPtr.Zero); if (mesa == IntPtr.Zero) throw new Exception("desktop");
    if (RegLoadAppKeyW(arquivo, out chave, 0xF003F, 0, 0) != 0) throw new Exception("hive");
  }
  public static void Por(string nome, int v) { IntPtr k; if (RegCreateKeyExW(chave, "Software\\winshell\\Teste\\Rolagem", 0, null, 0, 0xF003F, IntPtr.Zero, out k, IntPtr.Zero) != 0) throw new Exception("key"); RegSetValueExW(k, nome, 0, 4, ref v, 4); RegCloseKey(k); }
  public static int Programa(string exe, string args) {
    var s = new SI(); s.cb = Marshal.SizeOf(s); s.desk = "winshell-prova"; PI o;
    if (!CreateProcessW(exe, new StringBuilder("\"" + exe + "\" " + args), IntPtr.Zero, IntPtr.Zero, false, 0, IntPtr.Zero, null, ref s, out o)) throw new Exception(exe); return o.pid;
  }
  public static void Avisar(string m = "winshell.rolagem", int w = 0) { var t = new Thread(() => { SetThreadDesktop(mesa); PostMessageW((IntPtr)0xffff, RegisterWindowMessageW(m), (IntPtr)w, IntPtr.Zero); }); t.Start(); t.Join(); }
  public static void Fechar(long h) { PostMessageW((IntPtr)h, 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static List<string> Janelas() {
    var v = new List<string>();
    EnumDesktopWindows(mesa, (h, l) => { if (!IsWindowVisible(h)) return true; var c = new StringBuilder(200); GetClassNameW(h, c, 200); R r; DwmGetWindowAttribute(h, 9, out r, 16);
      if (r.D - r.L > 40) v.Add(string.Format("{0}|{1}|{2}|{3}|{4}|{5}", h, c, r.L, r.T, r.D - r.L, r.B - r.T)); return true; }, IntPtr.Zero);
    return v;
  }
  public static void Acabar() { RegCloseKey(chave); CloseDesktop(mesa); }
}
'@
$env:WINSHELL_PROVA = "$pasta\prefs.dat"
$falhas = 0; $meus = @()
function Confere($t, $ok) { if (-not $ok) { $script:falhas++ }; "$(if ($ok) { 'ok    ' } else { 'FALHOU' }) $t" }
function Apps { [P]::Janelas() | ForEach-Object { $p = $_.Split('|'); [pscustomobject]@{ H = [long]$p[0]; Classe = $p[1]; X = [int]$p[2]; Y = [int]$p[3]; L = [int]$p[4]; A = [int]$p[5] } } | Where-Object Classe -in 'WinshellArquivos', 'WinshellTarefas', 'WinshellAjustes', 'WinshellImagens' }
function Mostra($l) { $l | ForEach-Object { "         $($_.Classe) $($_.X),$($_.Y) $($_.L)x$($_.A)" } }
function Cobre($l) { $n = 0; for ($i = 0; $i -lt $l.Count; $i++) { for ($j = $i + 1; $j -lt $l.Count; $j++) { $a = $l[$i]; $b = $l[$j]; if ([Math]::Min($a.X + $a.L, $b.X + $b.L) - [Math]::Max($a.X, $b.X) -gt 1 -and [Math]::Min($a.Y + $a.A, $b.Y + $b.A) - [Math]::Max($a.Y, $b.Y) -gt 1) { $n++ } } }; $n }
function Jeito($m, $v) { [P]::Por('Modo', $m); [P]::Por('Vao', $v); [P]::Avisar(); Start-Sleep -Milliseconds 2200 }
try {
  [P]::Abrir("$pasta\prefs.dat"); [P]::Por('Modo', 1); [P]::Por('Vao', 8); [P]::Por('Largura', 1)
  Add-Type -AssemblyName System.Windows.Forms; $tela = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $W = $tela.Width; "screen $W x $($tela.Height)"
  $meus += [P]::Programa("$Bin\winshell.exe", '--ao-lado'); Start-Sleep 14
  $meus += [P]::Programa("$Bin\winshell-arquivos.exe", "`"$pasta`""); Start-Sleep 4
  $l = @(Apps); Mostra $l
  Confere 'scrolling: the first window takes the left half' ($l.Count -eq 1 -and $l[0].X -eq 8 -and [Math]::Abs($l[0].L - ($W - 24) / 2) -le 1)
  $meus += [P]::Programa("$Bin\winshell-tarefas.exe", ''); Start-Sleep 4
  $l = @(Apps | Sort-Object X); Mostra $l
  Confere 'scrolling: the second takes exactly the other half' ($l.Count -eq 2 -and (Cobre $l) -eq 0 -and $l[0].X -eq 8 -and [Math]::Abs($l[1].X + $l[1].L - $W + 8) -le 1 -and [Math]::Abs($l[1].X - $l[0].X - $l[0].L - 8) -le 1)
  foreach ($v in 0, 14, 24, 8) { Jeito 1 $v; $l = @(Apps | Sort-Object X); Confere "scrolling, gap $v`: both whole on screen, same size" ((Cobre $l) -eq 0 -and $l[0].X -ge $v -and $l[1].X + $l[1].L -le $W - $v + 1 -and [Math]::Abs($l[0].L - $l[1].L) -le 1) }
  $meus += [P]::Programa("$Bin\winshell-ajustes.exe", 'janelas'); Start-Sleep 4
  $meus += [P]::Programa("$Bin\winshell-imagens.exe", ''); Start-Sleep 4
  foreach ($v in 0, 8, 14, 24, 0, 24, 8) {
    Jeito 2 $v; $l = @(Apps); $c = Cobre $l
    $dentro = @($l | Where-Object { $_.X -ge 0 -and $_.Y -ge 0 -and $_.X + $_.L -le $W + 1 -and $_.Y + $_.A -le $tela.Height + 1 }).Count
    Confere "tiling, gap $v`: four windows, none over another, all on screen" ($l.Count -eq 4 -and $c -eq 0 -and $dentro -eq 4); if ($v -in 8, 24) { Mostra $l }
  }
  foreach ($m in 1, 2, 1, 2) { [P]::Por('Modo', $m); [P]::Avisar(); Start-Sleep -Milliseconds 150 }
  Start-Sleep 3; $l = @(Apps); Confere 'tiling, after switching quickly: none over another' ($l.Count -eq 4 -and (Cobre $l) -eq 0)
  # Fora da área de trabalho em uso o Windows não conta que uma janela fechou: o mesmo aviso (HSHELL_WINDOWDESTROYED) vai à mão.
  [P]::Fechar(($l | Where-Object Classe -eq 'WinshellAjustes').H); Start-Sleep 2; [P]::Avisar('SHELLHOOK', 2); Start-Sleep 2
  $l = @(Apps); Mostra $l; Confere 'tiling: closing one gives its space back' ($l.Count -eq 3 -and (Cobre $l) -eq 0 -and ($l | ForEach-Object { $_.L * $_.A } | Measure-Object -Sum).Sum -gt $W * $tela.Height * 0.85)
  Confere 'winshell is still running' ([bool](Get-Process -Id $meus[0] -ErrorAction SilentlyContinue))
}
finally {
  $meus | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }; [P]::Acabar(); Remove-Item Env:WINSHELL_PROVA
  Start-Sleep 1; Remove-Item -Recurse -Force $pasta -ErrorAction SilentlyContinue
}
if ($falhas) { "$falhas failed"; exit 1 }
