# Test recordings from the Windows voices into test\ (no microphone, no network).
Add-Type -AssemblyName System.Speech
$ziel = Join-Path (Split-Path $PSScriptRoot) 'test'
New-Item -ItemType Directory -Force $ziel | Out-Null
$format = New-Object Speech.AudioFormat.SpeechAudioFormatInfo(16000, 'Sixteen', 'Mono')
function New-Ton($name, $teile) {
  $s = New-Object Speech.Synthesis.SpeechSynthesizer
  $s.SetOutputToWaveFile((Join-Path $ziel "$name.wav"), $format)
  $p = New-Object Speech.Synthesis.PromptBuilder
  foreach ($t in $teile) {
    if ($t -is [int]) { $p.AppendBreak([TimeSpan]::FromMilliseconds($t)); continue }
    $voice = 'Microsoft Hedda Desktop'
    if ($t.StartsWith('en:')) { $voice = 'Microsoft Zira Desktop' }
    $p.StartVoice($voice)
    $p.AppendText(($t -replace '^en:', ''))
    $p.EndVoice()
  }
  $s.Speak($p); $s.Dispose()
}
New-Ton 'claude' @('Ich frage jetzt', 'en:Claude', ', ob das Programm so funktioniert.', 700, 'Danach soll', 'en:Claude', 'den Fehler im Overlay beheben.', 500, 'Und am Ende schaut', 'en:Claude Code', 'noch einmal alles durch.')
New-Ton 'pausen' @('Wie wäre es, wenn dieses Tool nicht jedes Mal den ganzen Text analysiert,', 600, 'sondern nur das letzte Stück?', 800, 'Dann schaut es', 450, 'ein paar Wörter zurück,', 400, 'oder noch mehr, oder noch weniger.', 1000, 'Das Transkript ist noch nicht gut.')
New-Ton 'lang' @('Ich würde gerne wissen, ob das Programm auch dann noch zuverlässig arbeitet, wenn ich sehr lange rede und dabei fast gar keine Pause mache, weil ich meistens einfach weiter spreche und mir beim Reden erst überlege, wie der Satz enden soll, und am Ende soll trotzdem alles richtig geschrieben dastehen, mit Kommas und Punkten, damit ich nichts mehr nachbessern muss und direkt weiter arbeiten kann.', 300, 'Außerdem möchte ich, dass das Einfügen sofort passiert, sobald ich die Taste drücke, egal ob ich zehn Sekunden oder zwei Minuten gesprochen habe.')
New-Ton 'mix' @('Heute schneide ich das Video fertig.', 800, 'en:Then I will upload it to the client tonight.', 800, 'Danach mache ich Feierabend.')
Get-ChildItem $ziel -Filter *.wav | ForEach-Object { '{0} {1:n1} s' -f $_.Name, (($_.Length - 46) / 32000) }
