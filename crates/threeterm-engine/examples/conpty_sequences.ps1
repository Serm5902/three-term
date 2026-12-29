# Emits the sequences ThreeTerm depends on, each between <name> and </name>, and prints what the
# terminal answers. Run it through the `conpty_probe` example; see docs/conpty.md.

$console = Add-Type -PassThru -Namespace ThreeTerm -Name Console -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern IntPtr GetStdHandle(int id);
[DllImport("kernel32.dll")] public static extern bool SetConsoleMode(IntPtr handle, uint mode);
'@
# Input: ENABLE_VIRTUAL_TERMINAL_INPUT alone, as a raw-mode TUI uses it.
$inputReady = $console::SetConsoleMode($console::GetStdHandle(-10), 0x200)
# Output: ENABLE_PROCESSED_OUTPUT, ENABLE_WRAP_AT_EOL_OUTPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING.
$outputReady = $console::SetConsoleMode($console::GetStdHandle(-11), 0x7)
if (-not ($inputReady -and $outputReady)) { throw 'could not set the console modes' }

$stdin = [Console]::OpenStandardInput()
$stdout = [Console]::OpenStandardOutput()
$buffer = [byte[]]::new(256)
$script:pending = $null

function Send-Text([string]$Text) {
    $bytes = [Text.Encoding]::UTF8.GetBytes($Text)
    $stdout.Write($bytes, 0, $bytes.Length)
    $stdout.Flush()
}

# A read cannot be cancelled, so one that times out is kept for the next call.
function Receive-Text {
    $text = ''
    while ($true) {
        $script:pending ??= $stdin.ReadAsync($buffer, 0, $buffer.Length)
        if (-not $script:pending.Wait(1000)) { break }
        $text += [Text.Encoding]::UTF8.GetString($buffer, 0, $script:pending.Result)
        $script:pending = $null
    }
    if ($text) { $text.Replace("`e", 'ESC').Replace("`r", 'CR') } else { 'nothing' }
}

$sequences = [ordered]@{
    'osc7'       = "`e]7;file://localhost/C:/probe`e\"
    'osc133'     = "`e]133;A`e\"
    'osc7501'    = "`e]7501;probe`e\"
    'osc9'       = "`e]9;probe`e\"
    'osc777'     = "`e]777;notify;title;probe`e\"
    'osc52'      = "`e]52;c;cHJvYmU=`e\"
    'kitty-push' = "`e[>1u"
    'sync'       = "`e[?2026hframe`e[?2026l"
}
foreach ($name in $sequences.Keys) {
    Send-Text "<$name>$($sequences[$name])</$name>`r`n"
}

$queries = [ordered]@{
    'kitty-query' = "`e[?u"
    'sync-query'  = "`e[?2026`$p"
    'shift-enter' = '[send shift+enter]'
}
foreach ($name in $queries.Keys) {
    Send-Text "<$name>$($queries[$name])</$name>`r`n"
    Send-Text "$name received: $(Receive-Text)`r`n"
}

Send-Text "<kitty-pop>`e[<u</kitty-pop>`r`n"
