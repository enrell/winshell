# Abre janelas de verdade e o winshell em uma máquina descartável, troca de jeito ao vivo e confere onde cada janela ficou.
# Mexe no registro, no papel de parede e na barra do Windows: só roda no GitHub Actions.
if (-not $env:GITHUB_ACTIONS) { throw 'Only for a disposable machine.' }
$ErrorActionPreference = 'Stop'
$raiz = Resolve-Path "$PSScriptRoot/../.."
$bin = "$raiz/target/release"; $fotos = "$raiz/target/telas"; New-Item -ItemType Directory -Force $fotos | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, D, B; }
  public delegate bool F(IntPtr h, IntPtr l);
  [DllImport("user32")] public static extern bool EnumWindows(F f, IntPtr l);
  [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder b, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder b, int n);
  [DllImport("dwmapi")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out R r, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] public static extern uint RegisterWindowMessageW(string s);
  [DllImport("user32")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr x);
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32")] public static extern bool SystemParametersInfoW(uint a, uint p, ref R r, uint f);
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [StructLayout(LayoutKind.Sequential)] public struct B { public int N; public IntPtr H; public uint M; public uint E; public R C; public IntPtr P; }
  [DllImport("shell32")] public static extern UIntPtr SHAppBarMessage(uint m, ref B d);
  public static string Quem(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); try { return System.Diagnostics.Process.GetProcessById((int)p).ProcessName; } catch { return "?"; } }
  public static R Livre() { R r = new R(); SystemParametersInfoW(48, 0, ref r, 0); return r; }
  public static List<string> Janelas() {
    var v = new List<string>();
    EnumWindows((h, l) => { if (!IsWindowVisible(h)) return true; var t = new StringBuilder(200); var c = new StringBuilder(200); GetWindowTextW(h, t, 200); GetClassNameW(h, c, 200); R r; DwmGetWindowAttribute(h, 9, out r, 16);
      if (r.D - r.L > 40) v.Add(string.Format("{0}|{1}|{2}|{3}|{4}|{5}|{6}", h, c, t, r.L, r.T, r.D - r.L, r.B - r.T)); return true; }, IntPtr.Zero);
    return v;
  }
}
'@
[void][W]::SetProcessDPIAware()
$log = [System.Collections.Generic.List[string]]::new(); $script:falhas = 0
function Diz($t) { Write-Host $t; $log.Add($t) }
function Confere($t, $ok) { if (-not $ok) { $script:falhas++ }; Diz "$(if ($ok) { 'ok    ' } else { 'FALHOU' }) $t" }
function Foto($n) {
  $r = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; $b = [Drawing.Bitmap]::new($r.Width, $r.Height); $g = [Drawing.Graphics]::FromImage($b)
  $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $b.Save("$fotos/$n.png"); $g.Dispose(); $b.Dispose()
}
function Ponto($x, $y) { $b = [Drawing.Bitmap]::new(1, 1); $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($x, $y, 0, 0, $b.Size); $c = $b.GetPixel(0, 0); $g.Dispose(); $b.Dispose(); "$($c.R),$($c.G),$($c.B)" }
# O que o Windows responde a quem pede para gravar sem a moldura em volta da tela. Perguntado pelo PowerShell antigo, que fala com o Windows Runtime.
function SemMoldura {
  $f = "$env:TEMP/sem-moldura.ps1"
  Set-Content $f @'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[void][Windows.Graphics.Capture.GraphicsCaptureAccess, Windows.Graphics.Capture, ContentType = WindowsRuntime]
[void][Windows.Graphics.Capture.GraphicsCaptureAccessKind, Windows.Graphics.Capture, ContentType = WindowsRuntime]
[void][Windows.Security.Authorization.AppCapabilityAccess.AppCapabilityAccessStatus, Windows.Security.Authorization, ContentType = WindowsRuntime]
$como = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
$pedido = [Windows.Graphics.Capture.GraphicsCaptureAccess]::RequestAccessAsync([Windows.Graphics.Capture.GraphicsCaptureAccessKind]::Borderless)
$t = $como.MakeGenericMethod([Windows.Security.Authorization.AppCapabilityAccess.AppCapabilityAccessStatus]).Invoke($null, @($pedido))
if ($t.Wait(5000)) { "$($t.Result)" } else { 'no answer' }
'@
  (powershell -NoProfile -ExecutionPolicy Bypass -File $f 2>&1 | Out-String).Trim()
}
function Onde($t) { $r = [W]::Livre(); Diz "       $t`: free $($r.L),$($r.T) to $($r.D),$($r.B); taskbar found: $([W]::Quem([W]::FindWindowW('Shell_TrayWnd', $null))); in front: $([W]::Quem([W]::GetForegroundWindow()))" }
function Abre($p, $a) { if ($a) { $x = Start-Process -PassThru "$bin/$p.exe" $a } else { $x = Start-Process -PassThru "$bin/$p.exe" }; Start-Sleep 2; if ($x.HasExited) { Diz ('       {0} left: 0x{1:X8}' -f $p, $x.ExitCode) } }
function Tecla([byte[]]$k) { foreach ($x in $k) { [W]::keybd_event($x, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }; [array]::Reverse($k); foreach ($x in $k) { [W]::keybd_event($x, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 } }
function Encaixe($a) { $r = [W+R]::new(); [void][W]::SystemParametersInfoW($a, 0, [ref]$r, 0); $r.L }
function Clique($x, $y) { [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 300; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
function Nossas { [W]::Janelas() | ForEach-Object { $p = $_.Split('|'); [pscustomobject]@{ H = [IntPtr][long]$p[0]; Classe = $p[1]; Titulo = $p[2]; X = [int]$p[3]; Y = [int]$p[4]; L = [int]$p[5]; A = [int]$p[6] } } }
$apps = { Nossas | Where-Object { $_.Classe -in 'WinshellArquivos', 'WinshellTarefas', 'WinshellAjustes', 'WinshellImagens', 'Notepad', 'MSPaintApp', 'WordPadClass' } }
$chave = 'HKCU:\Software\winshell\Rolagem'
function Jeito($m) {
  if (-not (Test-Path $chave)) { New-Item -Force $chave | Out-Null }; Set-ItemProperty $chave Modo $m -Type DWord
  [void][W]::PostMessageW([IntPtr]0xffff, [W]::RegisterWindowMessageW('winshell.rolagem'), 0, 0); Start-Sleep 2
}
function Cobre($l) { $n = 0; for ($i = 0; $i -lt $l.Count; $i++) { for ($j = $i + 1; $j -lt $l.Count; $j++) { $a = $l[$i]; $b = $l[$j]; if ([Math]::Min($a.X + $a.L, $b.X + $b.L) - [Math]::Max($a.X, $b.X) -gt 2 -and [Math]::Min($a.Y + $a.A, $b.Y + $b.A) - [Math]::Max($a.Y, $b.Y) -gt 2) { $n++ } } }; $n }
function Mostra($l) { $l | ForEach-Object { Diz "       $($_.Classe) $($_.X),$($_.Y) $($_.L)x$($_.A)" } }

# As janelas têm tamanho mínimo: em 1024 de largura elas não caberiam lado a lado.
try { Set-DisplayResolution -Width 1920 -Height 1080 -Force; Start-Sleep 3 } catch { Diz "resolution: $_" }
$tela = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; Diz "screen $($tela.Width)x$($tela.Height)"
# As telas de boas-vindas da máquina não são assunto nosso.
Get-Process ServerManager, SystemPropertiesAdvanced -ErrorAction SilentlyContinue | Stop-Process -Force
Nossas | Where-Object { $_.Classe -eq 'CASCADIA_HOSTING_WINDOW_CLASS' } | ForEach-Object { [void][W]::ShowWindow($_.H, 6) }
Nossas | Where-Object { $_.Titulo -eq 'System Properties' } | ForEach-Object { [void][W]::PostMessageW($_.H, 0x10, 0, 0) }
Onde 'start'
# Uma faixa qualquer, sem o winshell: o Windows desta máquina reserva espaço para alguém?
$fx = [System.Windows.Forms.Form]::new(); $bd = [W+B]::new(); $bd.N = [Runtime.InteropServices.Marshal]::SizeOf($bd); $bd.H = $fx.Handle; $bd.E = 1; $bd.M = 0x8001
$cx = [W+R]::new(); $cx.D = $tela.Width; $cx.B = 40; $bd.C = $cx
[void][W]::SHAppBarMessage(0, [ref]$bd); [void][W]::SHAppBarMessage(3, [ref]$bd); Start-Sleep 1; Onde 'someone else reserves 40'
$script:reserva = [W]::Livre().T -ge 40; [void][W]::SHAppBarMessage(1, [ref]$bd); Start-Sleep 1; $fx.Dispose()
Abre winshell-arquivos "$raiz"; Start-Sleep 2
Abre winshell-tarefas; Start-Sleep 2
Abre winshell-ajustes janelas; Start-Sleep 3
Foto '0-antes'
New-Item -Force $chave | Out-Null; Set-ItemProperty $chave Modo 0 -Type DWord
$era = @(0x82, 0x90, 0x8E | ForEach-Object { Encaixe $_ }); Diz "       Windows snapping before: $era"
Abre winshell; Start-Sleep 6; Onde 'winshell open'; Start-Sleep 6; Onde 'later'
Nossas | ForEach-Object { Diz "  $($_.Classe) | $($_.Titulo) | $($_.X),$($_.Y) $($_.L)x$($_.A)" }
Confere 'the bar is on screen' ([bool](Nossas | Where-Object { $_.Classe -like 'WinshellTopo' }))
$soltas = & $apps; Mostra $soltas
Foto '1-soltas'

Jeito 2
$l = @(& $apps); Mostra $l
Confere 'tiling: three windows, none over another' ($l.Count -eq 3 -and (Cobre $l) -eq 0)
$livre = [W]::Livre(); $area = ($l | ForEach-Object { $_.L * $_.A } | Measure-Object -Sum).Sum / (($livre.D - $livre.L) * ($livre.B - $livre.T))
Confere "tiling: they use the whole screen ($([Math]::Round($area * 100))%)" ($area -gt 0.9)
Foto '2-lado'
Abre winshell-imagens; Start-Sleep 4
$l = @(& $apps); Mostra $l
Confere 'tiling: a fourth window makes room for itself' ($l.Count -eq 4 -and (Cobre $l) -eq 0)
Foto '2-lado-quatro'
Confere 'tiling: Windows snapping is off' ((Encaixe 0x82) -eq 0 -and (Encaixe 0x90) -eq 0 -and (Encaixe 0x8E) -eq 0)
foreach ($v in 0, 14, 24, 8) { Set-ItemProperty $chave Vao $v -Type DWord; Jeito 2; $l = @(& $apps); Confere "tiling, gap $v`: none over another" ($l.Count -eq 4 -and (Cobre $l) -eq 0); if ($v -eq 24) { Foto '2-lado-vao' } }
$da = [W]::GetForegroundWindow(); $p = $l | Where-Object { $_.H -ne $da } | Select-Object -First 1
[void][W]::SetCursorPos($p.X + 60, $p.Y + $p.A - 40); [W]::mouse_event(1, 5, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100; [W]::mouse_event(1, 40, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
Confere 'the pointer alone brings focus to another window' ([W]::GetForegroundWindow() -eq $p.H)
Set-ItemProperty $chave FocoMouse 0 -Type DWord; Jeito 2; $q = $l | Where-Object { $_.H -ne $p.H } | Select-Object -First 1
[void][W]::SetCursorPos($q.X + 60, $q.Y + $q.A - 40); [W]::mouse_event(1, 40, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
Confere 'turned off, it does not' ([W]::GetForegroundWindow() -eq $p.H)
Set-ItemProperty $chave FocoMouse 1 -Type DWord; Jeito 2
$l = @(& $apps); $antes = $l | ForEach-Object { "$($_.H) $($_.X) $($_.Y)" }; $eu = $l | Where-Object { $_.H -eq [W]::GetForegroundWindow() }
Tecla 0x5B, 0x12, $(if ($eu.X -lt $tela.Width / 2 - 100) { 0x27 } else { 0x25 }); Start-Sleep 2; $n = @(& $apps); Mostra $n; Foto '2-lado-win-alt'
Confere 'tiling: Win+Alt+arrow moves the window, in the winshell way' ((Cobre $n) -eq 0 -and (Compare-Object $antes ($n | ForEach-Object { "$($_.H) $($_.X) $($_.Y)" })))
Tecla 0x5B, 0x11, 0x27; Tecla 0x5B, 0x11, 0x27; Start-Sleep 1; Onde 'after Win+Ctrl+Right'
Foto '2-lado-largura'
$n = @(& $apps); Confere 'tiling: Win+Ctrl+Right changes a size' ((Cobre $n) -eq 0 -and (Compare-Object ($l | ForEach-Object { "$($_.H)$($_.L)" }) ($n | ForEach-Object { "$($_.H)$($_.L)" })))
Tecla 0x5B, 0x10, 0x32; Start-Sleep 2; Foto '2-lado-area2'
Tecla 0x5B, 0x31; Start-Sleep 2; $l = @(& $apps | Where-Object { $_.X -ge 0 -and $_.X -lt $tela.Width -and $_.Y -ge 0 -and $_.Y -lt $tela.Height }); Mostra $l
Confere 'tiling: Win+Shift+2 sends one to workspace 2, Win+1 comes back to three' ($l.Count -eq 3)
Tecla 0x5B, 0x09; Start-Sleep -Milliseconds 1500; Foto '2-lado-visao'
Confere 'Win+Tab shows every window' ([bool](Nossas | Where-Object Classe -eq 'WinshellVisao'))
Tecla @(0x1B); Start-Sleep 1
Confere 'Esc closes it' (-not (Nossas | Where-Object Classe -eq 'WinshellVisao'))

Jeito 1
Foto '3-rolar'; $l = @(& $apps); Mostra $l
Confere 'scrolling: none over another' ((Cobre $l) -eq 0)

Jeito 3; Start-Sleep 2
Foto '4-mac'; Onde 'macOS'; $livre = [W]::Livre(); $l = @(& $apps); Mostra $l
$d = Nossas | Where-Object Classe -eq 'WinshellDoca'
Confere 'macOS: the Dock is on screen' ([bool]$d)
Confere "macOS: maximized windows leave the Dock and the bar free ($($livre.T) to $($livre.B) of $($tela.Height))" ($livre.B -lt $tela.Height - 50 -and $livre.T -gt 20)
Confere 'macOS: every window is back on screen' (@($l | Where-Object { $_.X -gt -50 -and $_.X -lt $tela.Width -and $_.Y -gt -50 -and $_.Y -lt $tela.Height }).Count -eq 4)
[void][W]::SetCursorPos($tela.Width / 2 - 200, $tela.Height - 40); Start-Sleep -Milliseconds 300; [void][W]::SetCursorPos($tela.Width / 2 - 195, $tela.Height - 38); Start-Sleep 2; Foto '4-mac-ampliado'
[void][W]::SetCursorPos($tela.Width / 2, 300); Start-Sleep 1
Tecla 0x5B, 0x09; Start-Sleep -Milliseconds 250; Foto '4-mac-visao-indo'; Start-Sleep -Milliseconds 1200; Foto '4-mac-visao'
Tecla @(0x27); Tecla @(0x0D); Start-Sleep -Milliseconds 1500; Foto '4-mac-escolhida'
Clique 18 15; Start-Sleep 1; Foto '4-mac-menu'; Tecla @(0x1B); Start-Sleep 1

Set-ItemProperty $chave DockEsconde 1 -Type DWord; Jeito 3; Start-Sleep 4
$livre = [W]::Livre(); Foto '5-mac-escondido'
Confere 'macOS: hidden, the Dock gives its space back' ($livre.B -ge $tela.Height - 4)
[void][W]::SetCursorPos($tela.Width / 2, $tela.Height - 1); Start-Sleep -Milliseconds 1500; Foto '5-mac-volta'
[void][W]::SetCursorPos($tela.Width / 2, 300); Start-Sleep 3
Set-ItemProperty $chave DockEsconde 0 -Type DWord

Jeito 0
Start-Sleep 1; $l = @(& $apps); Mostra $l; Foto '6-soltas'
$livre = [W]::Livre(); Confere 'floating: the Dock is gone, with its space' (-not (Nossas | Where-Object Classe -eq 'WinshellDoca') -and $livre.B -ge $tela.Height - 4)
function Volta($l) { $n = 0; foreach ($s in $soltas) { $a = $l | Where-Object H -eq $s.H; if ($a -and [Math]::Abs($a.X - $s.X) -le 4 -and [Math]::Abs($a.Y - $s.Y) -le 4 -and [Math]::Abs($a.L - $s.L) -le 4) { $n++ } }; $n }
$volta = Volta $l
Confere "floating: the windows went back to where they were ($volta of $($soltas.Count))" ($volta -eq $soltas.Count)
Confere 'floating: dragging to the edge is no longer from Windows' ((Encaixe 0x90) -eq 0)
$h = ($l | Where-Object Classe -eq 'WinshellArquivos').H; [void][W]::SetForegroundWindow($h); Start-Sleep 1; $livre = [W]::Livre(); $antes = @(& $apps) | Where-Object H -eq $h
if ([W]::GetForegroundWindow() -eq $h) {
  Tecla 0x5B, 0x25; Start-Sleep 1; $a = @(& $apps) | Where-Object H -eq $h; Mostra $a; Foto '6-soltas-encaixe'
  Confere 'floating: Win+Left snaps to the left half' ([Math]::Abs($a.X - 8) -le 2 -and [Math]::Abs($a.L - ($tela.Width - 24) / 2) -le 2)
  Tecla 0x5B, 0x12, 0x28; Start-Sleep 1; $a = @(& $apps) | Where-Object H -eq $h; Mostra $a
  Confere 'floating: Win+Alt+Down snaps to the bottom half' ([Math]::Abs($a.L - ($tela.Width - 16)) -le 2 -and [Math]::Abs($a.Y + $a.A - $livre.B + 8) -le 2)
  Tecla 0x5B, 0x10, 0x28; Start-Sleep 1; $a = @(& $apps) | Where-Object H -eq $h
  Confere 'floating: Win+Shift+Down gives the old size back' ([Math]::Abs($a.L - $antes.L) -le 2 -and [Math]::Abs($a.X - $antes.X) -le 2)
} else { Confere 'floating: the window came to the front for the snap test' $false }
# Captura de tela, com a tecla e o mouse.
[System.Windows.Forms.Clipboard]::Clear()
Tecla @(0x2C); Start-Sleep 3; Foto '9-captura'
Confere 'Print Screen freezes the screen to choose from' ([bool](Nossas | Where-Object { $_.Classe -like 'WinshellCaptura*' -and $_.L -ge $tela.Width }))
[void][W]::SetCursorPos(300, 300); Start-Sleep -Milliseconds 200; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
foreach ($i in 1..10) { [void][W]::SetCursorPos(300 + 40 * $i, 300 + 20 * $i); Start-Sleep -Milliseconds 30 }
Foto '9-captura-area'; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 3; Foto '9-captura-cartao'
Mostra (Nossas | Where-Object Classe -like 'WinshellCaptura*')
$f = Get-ChildItem "$([Environment]::GetFolderPath('MyPictures'))/Screenshots" -Filter *.png -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
$i = if ($f) { [Drawing.Image]::FromFile($f.FullName) }; Confere "dragging saves that area ($($i.Width) x $($i.Height))" ([Math]::Abs($i.Width - 400) -le 2 -and [Math]::Abs($i.Height - 200) -le 2)
# Só os formatos: o conteúdo o winshell entrega a quem cola, e este script está em segundo plano.
$d = [System.Windows.Forms.Clipboard]::GetDataObject()
Confere 'and copies it, in both formats programs read' ($d -and $d.GetDataPresent('PNG') -and $d.GetDataPresent('DeviceIndependentBitmap'))
Confere 'a program in the background only sees that there is something, not what' ($null -eq [System.Windows.Forms.Clipboard]::GetImage())
Tecla 0x5B, 0x10, 0x53; Start-Sleep 3; $c = [bool](Nossas | Where-Object { $_.Classe -like 'WinshellCaptura*' -and $_.L -ge $tela.Width }); Tecla @(0x1B); Start-Sleep 1
Confere 'Win+Shift+S does the same, and Esc closes it' ($c -and -not (Nossas | Where-Object { $_.Classe -like 'WinshellCaptura*' -and $_.L -ge $tela.Width }))

# Gravação de tela: Win+Shift+R escolhe o que gravar, Enter leva o monitor, e Win+Shift+R de novo para e guarda.
Diz "       media foundation: $(Test-Path "$env:WINDIR/System32/mfreadwrite.dll"), H.264 encoder: $(Test-Path "$env:WINDIR/System32/mfh264enc.dll")"
$videos = "$([Environment]::GetFolderPath('MyVideos'))/Screen Recordings"
[System.Windows.Forms.Clipboard]::Clear()
[void][W]::SetCursorPos($tela.Width / 2, $tela.Height / 2)
foreach ($raiz in 'HKLM:', 'HKCU:') {
  $k = "$raiz/SOFTWARE/Microsoft/Windows/CurrentVersion/CapabilityAccessManager/ConsentStore/graphicsCaptureWithoutBorder"
  Diz "       $raiz borderless capture: $((Get-ItemProperty $k -ErrorAction SilentlyContinue).Value), desktop apps: $((Get-ItemProperty "$k/NonPackaged" -ErrorAction SilentlyContinue).Value)"
}
$resposta = SemMoldura; Diz "       Windows on recording without a frame: $resposta"
# A beira esquerda da tela, que é só papel de parede, antes de pedir a gravação.
$beira = Ponto 0 ([int]($tela.Height * 0.65))
Tecla 0x5B, 0x10, 0x52; Start-Sleep 3; Foto '9-gravar'
Confere 'Win+Shift+R freezes the screen to choose what to record' ([bool](Nossas | Where-Object { $_.Classe -like 'WinshellCaptura*' -and $_.L -ge $tela.Width }))
Tecla @(0x0D); Start-Sleep 1; Foto '9-gravar-contagem'; Start-Sleep 4
Confere 'and records, with the control strip on screen' ([bool](Nossas | Where-Object Classe -eq 'WinshellCapturaGravando'))
$agora = Ponto 0 ([int]($tela.Height * 0.65))
# Só se cobra onde o Windows deixa: no Server e com a permissão desligada, a moldura é dele.
if ($resposta -eq 'Allowed') { Confere "without a yellow frame around the screen (left edge $beira before, $agora while recording)" ($agora -eq $beira) }
else { Diz "       frame check skipped (Windows answered $resposta): left edge $beira before, $agora while recording" }
# Movimento para o vídeo ter o que mostrar: o ponteiro anda e um menu abre e fecha.
foreach ($i in 1..60) { [void][W]::SetCursorPos(200 + 20 * $i, 200 + 8 * $i); Start-Sleep -Milliseconds 30 }
Tecla @(0x5B); Start-Sleep 2; Foto '9-gravando'; Tecla @(0x1B); Start-Sleep 2
Tecla 0x5B, 0x10, 0x52; Start-Sleep 6; Foto '9-gravado'
$v = Get-ChildItem $videos -Filter *.mp4 -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
Confere "Win+Shift+R again stops and saves the video ($($v.Length) bytes)" ($v -and $v.Length -gt 20000 -and -not (Get-ChildItem $videos -Filter *.partial.mp4))
Confere 'the video is copied as a file, ready to paste' ([System.Windows.Forms.Clipboard]::ContainsFileDropList())
Confere 'the strip is gone and the card is up' (-not (Nossas | Where-Object Classe -eq 'WinshellCapturaGravando') -and [bool](Nossas | Where-Object Classe -eq 'WinshellCapturaCartao'))
if ($v) { Copy-Item $v.FullName "$fotos/gravacao.mp4" }

# Player com um som feito aqui. O Windows Server não traz o tocador: mesmo sem tocar, a janela tem de abrir e responder.
$wav = "$env:TEMP/tom.wav"; $n = 8000 * 20; $m = [IO.MemoryStream]::new(); $w = [IO.BinaryWriter]::new($m)
$w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $n)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt ')); $w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]8000); $w.Write([int]8000); $w.Write([int16]1); $w.Write([int16]8)
$w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]$n); $w.Write([byte[]](0..($n - 1) | ForEach-Object { 128 + ($_ % 40) })); [IO.File]::WriteAllBytes($wav, $m.ToArray())
Abre winshell-player "`"$wav`""; Start-Sleep 3; Foto '10-player'
$p = Nossas | Where-Object Classe -eq 'WinshellPlayer'; Mostra $p; Confere 'the player opens' ([bool]$p)
if ($p) {
  [void][W]::SetForegroundWindow($p.H); Start-Sleep 1; Tecla @(0x7A); Start-Sleep 2; Foto '10-player-cheio'; $q = Nossas | Where-Object Classe -eq 'WinshellPlayer'; Mostra $q
  Confere 'F11 fills the screen' ($q.X -le 0 -and $q.Y -le 0 -and $q.L -ge $tela.Width -and $q.A -ge $tela.Height)
  Tecla @(0x7A); Start-Sleep 2; $q = Nossas | Where-Object Classe -eq 'WinshellPlayer'; Confere 'F11 again gives the old size back' ([Math]::Abs($q.L - $p.L) -le 2 -and [Math]::Abs($q.X - $p.X) -le 2)
  [void][W]::PostMessageW($p.H, 0x10, 0, 0); Start-Sleep 2; Confere 'the player closes' (-not (Get-Process winshell-player -ErrorAction SilentlyContinue))
}
foreach ($m in 1, 2, 3, 2, 0, 3, 1) { Set-ItemProperty $chave Modo $m -Type DWord; [void][W]::PostMessageW([IntPtr]0xffff, [W]::RegisterWindowMessageW('winshell.rolagem'), 0, 0); Start-Sleep -Milliseconds 250 }
Start-Sleep 2; Confere 'still running after switching quickly' ([bool](Get-Process winshell -ErrorAction SilentlyContinue)); Foto '7-depressa'
& "$bin/winshell.exe" --sair; Start-Sleep 4; Foto '8-saiu'
Confere 'quitting brings the Windows taskbar back' ([bool](Nossas | Where-Object Classe -eq 'Shell_TrayWnd'))
$fim = @(0x82, 0x90, 0x8E | ForEach-Object { Encaixe $_ }); Confere "quitting gives Windows its snapping back ($fim)" ("$fim" -eq "$era")
$l = @(& $apps); Mostra $l; $volta = Volta $l; Confere "quitting puts the windows back too ($volta of $($soltas.Count))" ($volta -eq $soltas.Count)
# Encerrada por um gerenciador de tarefas, a barra não arruma nada: o guarda devolve a do Windows e traz as janelas que esperavam fora da tela.
Abre winshell; Start-Sleep 6; Jeito 1; Start-Sleep 2; $l = @(& $apps); Mostra $l
$fora = { param($v) @($v | Where-Object { $_.X -ge $tela.Width -or $_.X + $_.L -le 0 }).Count }
Diz "       scrolling: $(& $fora $l) window(s) waiting off screen"
Confere 'a guard waits on the side' ([bool](Get-Process winshell-guarda -ErrorAction SilentlyContinue))
Stop-Process -Name winshell -Force; Start-Sleep 6; Foto '11-encerrado'
Confere 'ended by a task manager, the Windows taskbar still comes back' ([bool](Nossas | Where-Object Classe -eq 'Shell_TrayWnd'))
$fim = @(0x82, 0x90, 0x8E | ForEach-Object { Encaixe $_ }); Confere "and so does its snapping ($fim)" ("$fim" -eq "$era")
$l = @(& $apps); Mostra $l; Confere 'and no window is left off screen' ($l.Count -eq 4 -and (& $fora $l) -eq 0)
Confere 'and the guard is done' (-not (Get-Process winshell-guarda -ErrorAction SilentlyContinue))
$log | Set-Content "$fotos/resultado.txt"
Get-Process winshell* -ErrorAction SilentlyContinue | Stop-Process -Force
if ($script:falhas) { Write-Host "$($script:falhas) failed"; exit 1 }
