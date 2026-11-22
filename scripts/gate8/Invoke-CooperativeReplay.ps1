[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$LaunchPlan,
    [Parameter(Mandatory)][string]$Runtime,
    [Parameter(Mandatory)][string]$Work,
    [Parameter(Mandatory)][string]$Evidence,
    [switch]$VerifyRestart,
    [switch]$VerifyPositionCheckpoint,
    [switch]$VerifyMotionTiming,
    [switch]$Quic,
    [ValidateRange(0, 500)][double]$AddedRoundTripMs = 0,
    [ValidateSet('lan', 'nominal', 'degraded', 'reordered', 'upload-limited')][string]$NetworkProfile,
    [ValidateRange(0, 2147483647)][int]$NetworkSeed = 3701
)
$ErrorActionPreference = 'Stop'
if ($VerifyPositionCheckpoint -and -not $VerifyRestart) {
    throw 'La vérification des positions exige le redémarrage du serveur.'
}
if ($NetworkProfile) {
    if ($AddedRoundTripMs -gt 0) { throw 'Choisissez un profil réseau ou un délai constant.' }
    $Quic = $true
    $NetworkProfile = $NetworkProfile.ToLowerInvariant()
}
$useRelay = $NetworkProfile -or $AddedRoundTripMs -gt 0
$launch = Get-Content -LiteralPath $LaunchPlan -Raw | ConvertFrom-Json
$binary = (Resolve-Path -LiteralPath $Runtime).Path
if ((Get-FileHash -LiteralPath $binary).Hash -ne $launch.executable_sha256) {
    throw 'Le runtime doit correspondre au plan du jeu installé.'
}
$workPath = [IO.Path]::GetFullPath($Work)
$evidencePath = [IO.Path]::GetFullPath($Evidence)
if ((Test-Path -LiteralPath $workPath) -or (Test-Path -LiteralPath $evidencePath)) {
    throw 'Utilisez deux destinations neuves pour les résultats.'
}
$null = New-Item -ItemType Directory -Path $workPath,$evidencePath

function Start-Module([string]$Mode, [string]$Config, [string]$Name, [bool]$Hidden) {
    $settings = [Diagnostics.ProcessStartInfo]::new($binary)
    $settings.CreateNoWindow = $Hidden
    $settings.ArgumentList.Add($Mode)
    $settings.ArgumentList.Add($Config)
    $arguments = @($launch.arguments)
    $arguments[[array]::IndexOf($arguments, '--cache')+1] = Join-Path $workPath "$Name-cache"
    $arguments[[array]::IndexOf($arguments, '--save-root')+1] = Join-Path $workPath "$Name-saves"
    $qualityIndex = [array]::IndexOf($arguments, '--default-quality')
    if ($qualityIndex -ge 0) { $arguments[$qualityIndex+1] = 'medium' }
    else { $arguments += @('--default-quality','medium') }
    foreach ($argument in $arguments) { $settings.ArgumentList.Add($argument) }
    Start-LoggedProcess $settings $Name
}

function Start-LoggedProcess([Diagnostics.ProcessStartInfo]$Settings, [string]$Name) {
    $Settings.WorkingDirectory = $workPath
    $Settings.RedirectStandardOutput = $true
    $Settings.RedirectStandardError = $true
    $process = [Diagnostics.Process]::Start($Settings)
    $outputFile = [IO.FileStream]::new(
        (Join-Path $workPath "$Name.out.log"), 'CreateNew', 'Write', 'Read', 1
    )
    $errorFile = [IO.File]::Open((Join-Path $workPath "$Name.err.log"), 'CreateNew', 'Write', 'Read')
    $pendOutput = $process.StandardOutput.BaseStream.CopyToAsync($outputFile)
    $pendError = $process.StandardError.BaseStream.CopyToAsync($errorFile)
    [pscustomobject]@{ Process=$process; Tasks=@($pendOutput,$pendError); Files=@($outputFile,$errorFile) }
}

function Direction([int]$At, [double]$X, [double]$Z) {
    @{type='Move'; at_ms=$At; world_axis=@($X,$Z)}
}

function Measure-LocalCorrections($Report) {
    if (-not $Report.PSObject.Properties['local_corrections']) { return }
    $trace = $Report.local_corrections
    $elapsed = [double]$Report.replay_elapsed_ms
    if ($trace.truncated -or -not [double]::IsFinite($elapsed) -or $elapsed -le 0) {
        throw "Trace de correction incomplète pour la place $($Report.seat)."
    }
    $distances = @(foreach ($sample in $trace.applied) {
        $distance = [double]$sample.displacement_m
        $at = [double]$sample.replay_elapsed_ms
        if (-not [double]::IsFinite($distance) -or $distance -le 0 -or
            -not [double]::IsFinite($at) -or $at -lt 0 -or $at -gt $elapsed) {
            throw "Correction hors trace pour la place $($Report.seat)."
        }
        $distance
    })
    [Array]::Sort($distances)
    $count = $distances.Count
    @{
        seat = $Report.seat
        elapsed_ms = $elapsed
        corrections = $count
        corrections_per_minute = $count * 60000 / $elapsed
        correction_p95_m = if ($count) { $distances[[Math]::Ceiling(.95 * $count) - 1] } else { $null }
        correction_max_m = if ($count) { $distances[-1] } else { $null }
    }
}

function Measure-QuicConfirmation($Report) {
    if (-not $Report.PSObject.Properties['motion_confirmations']) { return }
    $confirmations = @($Report.motion_confirmations)
    if (-not $confirmations.Count) { throw "Confirmations QUIC absentes pour la place $($Report.seat)." }
    foreach ($sample in $confirmations) {
        if ($sample.zone_tick -le 0 -or $sample.input_sequence -le 0 -or $sample.applied_input -lt $sample.input_sequence -or
            $null -eq $sample.quic_rtt_ms -or -not [double]::IsFinite($sample.quic_rtt_ms) -or $sample.quic_rtt_ms -lt 0 -or
            -not [double]::IsFinite($sample.elapsed_ms) -or $sample.elapsed_ms -lt 0) {
            throw "Confirmation QUIC incomplète pour la place $($Report.seat)."
        }
    }
    $confirmationTimes = @($confirmations | ForEach-Object { [double]$_.elapsed_ms } | Sort-Object)
    $roundTrips = @($confirmations | ForEach-Object { [double]$_.quic_rtt_ms } | Sort-Object)
    $index = [Math]::Ceiling(.95 * $confirmations.Count) - 1
    $budget = $roundTrips[$index] + 2 * (1000.0 / 60.0) + 15
    @{
        seat = $Report.seat
        samples = $confirmations.Count
        confirmation_p95_ms = $confirmationTimes[$index]
        quic_rtt_p95_ms = $roundTrips[$index]
        reference_budget_ms = $budget
        within_reference_budget = $confirmationTimes[$index] -le $budget
    }
}

$serverConfig = Join-Path $workPath 'server.json'
$campaignRoot = Join-Path $workPath 'campaign'
$keys = @(0,1 | ForEach-Object { [Convert]::ToHexString([Security.Cryptography.RandomNumberGenerator]::GetBytes(16)) })
$serverSettings = @{address='127.0.0.1:0'; keys=$keys; seconds=150; campaign=$campaignRoot}
if ($Quic) { $serverSettings.quic = $true }
$serverSettings | ConvertTo-Json |
    Set-Content -LiteralPath $serverConfig -Encoding utf8NoBOM

function Get-ServerValue(
    $Entry,
    [string]$Name,
    [string]$Signal = 'FORGE_COOP_SERVER_READY',
    [string]$Pattern = '127\.0\.0\.1:\d+'
) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $log = Join-Path $workPath "$Name.out.log"
    $readyPattern = '^' + [regex]::Escape($Signal) + ' (' + $Pattern + ')$'
    while ($timer.Elapsed.TotalSeconds -lt 30 -and -not $Entry.Process.HasExited) {
        foreach ($line in Get-Content -LiteralPath $log -Tail 10) {
            if ($line -match $readyPattern) { return $Matches[1] }
        }
        Start-Sleep -Milliseconds 50
    }
    $errorLog = Get-Content -LiteralPath (Join-Path $workPath "$Name.err.log") -Tail 10
    throw "$Name n’a pas publié le signal $Signal. $errorLog"
}

function Start-DelayRelay([string]$Address, [string]$Name) {
    $python = (Get-Command python -CommandType Application | Select-Object -First 1).Source
    $settings = [Diagnostics.ProcessStartInfo]::new($python)
    $settings.CreateNoWindow = $true
    $port = ([Net.IPEndPoint]::Parse($Address)).Port.ToString([cultureinfo]::InvariantCulture)
    $arguments = @((Join-Path $PSScriptRoot 'relay_stream_delay.py'), '--upstream-port', $port)
    if ($NetworkProfile) {
        $arguments += @('--profile',$NetworkProfile,'--seed',"$NetworkSeed",
            '--stop',(Join-Path $workPath "$Name.stop"),'--result',(Join-Path $evidencePath "$Name-network.json"))
    } else {
        $arguments += @('--added-round-trip-ms',$AddedRoundTripMs.ToString([cultureinfo]::InvariantCulture))
    }
    if ($Quic) { $arguments += '--datagrams' }
    foreach ($argument in $arguments) { $settings.ArgumentList.Add($argument) }
    Start-LoggedProcess $settings $Name
}

function Complete-ProfileRelay($Entry, [string]$Name) {
    [IO.File]::WriteAllText((Join-Path $workPath "$Name.stop"), '')
    if (-not $Entry.Process.WaitForExit(5000) -or $Entry.Process.ExitCode -ne 0) {
        throw "Le relais $Name a échoué avant le relevé réseau."
    }
    $report = Get-Content -LiteralPath (Join-Path $evidencePath "$Name-network.json") -Raw | ConvertFrom-Json
    if ($report.profile -ne $NetworkProfile -or $report.seed -ne $NetworkSeed -or
        $report.directions.clients_to_server.forwarded -le 0 -or $report.directions.server_to_clients.forwarded -le 0) {
        throw "Mesure incomplète du relais $Name."
    }
    $report
}

function Wait-Client($Entry) {
    if (-not $Entry.Process.WaitForExit(155000)) { throw 'Délai du client graphique dépassé.' }
    if ($Entry.Process.ExitCode -ne 0) { throw "Le client $($Entry.Process.Id) s’est arrêté en erreur." }
}

$processes = @()
$networkRuns = @()
try {
    # Bind port zero and publish the actual address from the server. No socket
    # probing race or dependency on a machine-wide fixed port.
    $firstServer = Start-Module '--coop-server' $serverConfig 'server' $true
    $processes += $firstServer
    $server = $firstServer.Process
    $address = Get-ServerValue $firstServer 'server'
    $certificate = if ($Quic) { Get-ServerValue $firstServer 'server' 'FORGE_COOP_SERVER_CERT' '[0-9a-f]{2,4096}' }
    if ($useRelay) {
        $relay = Start-DelayRelay $address 'relay'
        $processes += $relay
        $address = Get-ServerValue $relay 'relay' 'FORGE_COOP_DELAY_READY'
    }
    $cases = @(
        @{seat=0; name='hote'; pickup_at=2400; reconnect=$true},
        @{seat=1; name='invite'; pickup_at=2700; reconnect=$false}
    )
    $clients = foreach ($case in $cases) {
        $steps = @(
            (Direction 350 0 -1)
            (Direction 900 0 0)
            (Direction 1300 0 -1)
            (Direction 2020 0 0)
            @{type='Pickup'; at_ms=$case.pickup_at}
            @{type='Capture'; at_ms=3450}
        )
        if ($case.reconnect) { $steps += @{type='Reconnect'; at_ms=4300} }
        $steps += @(
            (Direction 5400 0 1)
            (Direction 6000 0 0)
            (Direction 6450 0 1)
            (Direction 6850 0 0)
            @{type='Exit'; at_ms=if ($VerifyPositionCheckpoint) {12050} else {8050}}
        )
        $config = Join-Path $workPath ($case.name + '.json')
        $clientSettings = @{
            address=$address; seat=$case.seat; key=$keys[$case.seat]
            replay=@{
                report=(Join-Path $evidencePath ($case.name + '-report.json'))
                capture=(Join-Path $evidencePath ($case.name + '.png'))
                steps=$steps
            }
        }
        if ($Quic) { $clientSettings.quic_certificate = $certificate }
        $clientSettings | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $config -Encoding utf8NoBOM
        $entry = Start-Module '--coop-client' $config $case.name $false
        $processes += $entry
        $entry
    }
    foreach ($entry in $clients) {
        Wait-Client $entry
    }
    if ($NetworkProfile) {
        $networkRuns += Complete-ProfileRelay $relay 'relay'
        if ($NetworkProfile -eq 'reordered') {
            foreach ($direction in @($networkRuns[0].directions.clients_to_server, $networkRuns[0].directions.server_to_clients)) {
                if ($direction.copies_forwarded -lt 1 -or $direction.originals_forwarded_out_of_order -lt 1) {
                    throw "Le relais n’a observé aucun doublon ou réordre dans un sens du trafic."
                }
            }
        }
        if ($NetworkProfile -eq 'upload-limited') {
            $upload = $networkRuns[0].upload_shaping
            if ($upload.forwarded_ipv4_bytes -lt 1 -or $upload.queued_datagrams -lt 1) {
                throw "Le trafic du rejeu n’a pas exercé la file du débit montant."
            }
        }
    }
    foreach ($name in 'hote','invite') {
        if (-not (Test-Path -LiteralPath (Join-Path $evidencePath "$name-report.json"))) {
            $diagnostic = Get-Content -LiteralPath (Join-Path $workPath "$name.err.log") -Tail 6
            throw "Le client $name a quitté avant la fin du scénario. $diagnostic"
        }
    }

    $hostReport = Get-Content -LiteralPath (Join-Path $evidencePath 'hote-report.json') -Raw | ConvertFrom-Json
    $guestReport = Get-Content -LiteralPath (Join-Path $evidencePath 'invite-report.json') -Raw | ConvertFrom-Json
    $joinHost = @($hostReport.events | Where-Object kind -eq 'both_online')
    $resume = @($hostReport.events | Where-Object kind -eq 'resume')
    $disconnect = @($hostReport.events | Where-Object kind -eq 'disconnect')
    $guestOffline = @($guestReport.events | Where-Object kind -eq 'remote_offline')
    $guestOnline = @($guestReport.events | Where-Object { $_.kind -eq 'remote_online' -and $_.tick -gt $guestOffline[0].tick })
    $pickups = @($hostReport.events + $guestReport.events | Where-Object kind -eq 'pickup')
    $winner = @($pickups | Where-Object accepted -eq $true)
    $refused = @($pickups | Where-Object accepted -eq $false)
    $ends = @($hostReport.events + $guestReport.events | Where-Object kind -eq 'exit')
    if ($hostReport.pid -eq $guestReport.pid -or $hostReport.joins -ne 2 -or $guestReport.joins -ne 1 -or
        $resume.Count -ne 1 -or $disconnect.Count -ne 1 -or $guestOffline.Count -ne 1 -or $guestOnline.Count -ne 1 -or
        $joinHost.Count -ne 1 -or $winner.Count -ne 1 -or $refused.Count -ne 1 -or
        $resume[0].taken -ne 1 -or $resume[0].inventory[0] -ne 1 -or $ends.Count -ne 2 -or
        @($ends | Where-Object { $_.taken -ne 1 -or $_.inventory[0] -ne 1 -or $_.inventory[1] -ne 0 }).Count) {
        throw 'La session, le ramassage exclusif ou la reprise ne correspondent pas aux attentes.'
    }
    if ([Math]::Abs($joinHost[0].local[2]-$winner[0].local[2]) -lt 2 -or
        [Math]::Abs($joinHost[0].remote[2]-$winner[0].remote[2]) -lt 2 -or
        [Math]::Abs($resume[0].local[2]-$disconnect[0].local[2]) -gt 0.1 -or
        [Math]::Abs($resume[0].local[0]-$disconnect[0].local[0]) -gt 0.1 -or
        [Math]::Abs($resume[0].local[2]-$ends[0].local[2]) -lt 1) {
        throw 'Déplacements autoritaires insuffisants avant ou après reconnexion.'
    }
    $metrics = @('local_projection','server_confirmation','remote_projection','pickup_confirmation')
    if (@($hostReport.samples + $guestReport.samples | Where-Object kind -eq 'input_queue_to_confirmation').Count) {
        $metrics += 'input_queue_to_confirmation'
    }
    if ($VerifyMotionTiming) {
        $motionStages = @('first_fixed_step','first_horizontal_displacement','first_motion_present_queued')
        foreach ($client in $hostReport,$guestReport) {
            $groups = @($client.samples | Where-Object kind -in $motionStages | Group-Object replay_step)
            if ($groups.Count -ne 4) {
                throw "Quatre séquences de mesure requises pour le client $($client.seat)."
            }
            foreach ($trial in $groups) {
                $fixed = @($trial.Group | Where-Object kind -eq 'first_fixed_step')
                $moved = @($trial.Group | Where-Object kind -eq 'first_horizontal_displacement')
                $presented = @($trial.Group | Where-Object kind -eq 'first_motion_present_queued')
                if ($fixed.Count -ne 1 -or $moved.Count -ne 1 -or $presented.Count -ne 1 -or
                    $fixed[0].milliseconds -gt $moved[0].milliseconds -or
                    $moved[0].milliseconds -gt $presented[0].milliseconds) {
                    throw "Étapes de mouvement absentes ou désordonnées pour le client $($client.seat), séquence $($trial.Name)."
                }
            }
        }
        $metrics += $motionStages
    }
    $summaries = foreach ($kind in $metrics) {
        $values = @($hostReport.samples + $guestReport.samples | Where-Object kind -eq $kind |
            ForEach-Object {[double]$_.milliseconds} | Sort-Object)
        $minimum = if ($kind -eq 'pickup_confirmation') { 2 } else { 4 }
        if ($values.Count -lt $minimum) { throw "Trop peu de mesures pour $kind." }
        @{
            metric=$kind; samples=$values.Count
            p50_ms=$values[[Math]::Ceiling(0.50*$values.Count)-1]
            p95_ms=$values[[Math]::Ceiling(0.95*$values.Count)-1]
            p99_ms=$values[[Math]::Ceiling(0.99*$values.Count)-1]
            max_ms=$values[-1]
        }
    }
    foreach ($name in 'hote.png','invite.png') {
        if (-not (Test-Path -LiteralPath (Join-Path $evidencePath $name) -PathType Leaf)) {
            throw "Capture absente : $name"
        }
    }
    $restart = $null
    if ($VerifyRestart) {
        $save = Join-Path $campaignRoot 'authoring.json'
        $beforeHash = (Get-FileHash -LiteralPath $save).Hash.ToLowerInvariant()
        $checkpoint = (Get-Content -LiteralPath $save -Raw | ConvertFrom-Json).checkpoint
        if ($checkpoint.session.state.sequence -ne 1 -or $checkpoint.session.state.receipts.Count -ne 1) {
            throw 'Le point de reprise doit contenir un seul ramassage validé.'
        }
        $positionCheckpoint = $null
        if ($VerifyPositionCheckpoint) {
            $savedTick = $checkpoint.session.state.tick
            $lastPickupTick = ($pickups.tick | Measure-Object -Maximum).Maximum
            $firstExitTick = ($ends.tick | Measure-Object -Minimum).Minimum
            if ($savedTick -le $lastPickupTick -or $savedTick -ge $firstExitTick) {
                throw 'Le déplacement doit être sauvegardé entre le dernier ramassage et la première sortie.'
            }
            $positionCheckpoint = foreach ($report in $hostReport,$guestReport) {
                $seat = $report.seat
                $exit = $report.events | Where-Object kind -eq 'exit'
                $pickup = $report.events | Where-Object kind -eq 'pickup'
                $saved = $checkpoint.session.state.actors.($checkpoint.roster[$seat]).position
                $errorX = $saved.x - $exit.local[0]
                $errorZ = $saved.z - $exit.local[2]
                $distance = [Math]::Sqrt($errorX*$errorX + $errorZ*$errorZ)
                $moved = [Math]::Abs($saved.z - $pickup.local[2])
                if ($distance -gt 0.1 -or $moved -lt 1.0) {
                    throw "La place $seat ne retrouve pas le déplacement effectué après le ramassage."
                }
                @{seat=$seat; saved_tick=$savedTick; exit_tick=$exit.tick
                    position_error_m=$distance; moved_after_pickup_m=$moved}
            }
        }
        $beforeProof = Join-Path $evidencePath 'campaign-before-restart.json'
        Copy-Item -LiteralPath $save -Destination $beforeProof
        if ((Get-FileHash -LiteralPath $beforeProof).Hash -ne $beforeHash) { throw 'La copie du point de reprise a divergé.' }

        $contender = Start-Module '--coop-server' $serverConfig 'server-contender' $true
        $processes += $contender
        if (-not $contender.Process.WaitForExit(15000) -or $contender.Process.ExitCode -eq 0) {
            throw 'Une deuxième instance a ouvert la campagne occupée.'
        }
        foreach ($task in $contender.Tasks) { $null = $task.GetAwaiter().GetResult() }
        $lockLog = Get-Content -LiteralPath (Join-Path $workPath 'server-contender.err.log') -Raw
        if ($lockLog -notmatch 'document is open for editing in another session') {
            throw 'Le refus de la deuxième instance ne provient pas du verrou de campagne.'
        }

        $server.Kill()
        $server.WaitForExit()
        if ((Get-FileHash -LiteralPath $save).Hash -ne $beforeHash) { throw 'Le fichier a changé après la fermeture forcée.' }

        # Simulate debris from an interrupted write on the isolated campaign.
        $pending = Join-Path $campaignRoot 'authoring.pending'
        if (Test-Path -LiteralPath $pending) { throw 'Un fichier en attente existe déjà.' }
        [IO.File]::WriteAllText($pending, '{"interrupted":')
        $pendingHash = (Get-FileHash -LiteralPath $pending).Hash
        $interrupted = Start-Module '--coop-server' $serverConfig 'server-interrupted' $true
        $processes += $interrupted
        if (-not $interrupted.Process.WaitForExit(15000) -or $interrupted.Process.ExitCode -eq 0) {
            throw 'Une écriture interrompue a été acceptée.'
        }
        foreach ($task in $interrupted.Tasks) { $null = $task.GetAwaiter().GetResult() }
        $interruptedLog = Get-Content -LiteralPath (Join-Path $workPath 'server-interrupted.err.log') -Raw
        if ($interruptedLog -notmatch 'écriture de campagne a été interrompue' -or
            (Get-FileHash -LiteralPath $pending).Hash -ne $pendingHash -or
            (Get-FileHash -LiteralPath $save).Hash -ne $beforeHash) {
            throw 'Le lancement refusé a altéré le point de reprise.'
        }
        Remove-Item -LiteralPath $pending

        $nextServer = Start-Module '--coop-server' $serverConfig 'server-restarted' $true
        $processes += $nextServer
        $address = Get-ServerValue $nextServer 'server-restarted'
        if ($Quic) {
            $certificate = Get-ServerValue $nextServer 'server-restarted' 'FORGE_COOP_SERVER_CERT' '[0-9a-f]{2,4096}'
        }
        if ($useRelay) {
            $relay = Start-DelayRelay $address 'relay-restarted'
            $processes += $relay
            $address = Get-ServerValue $relay 'relay-restarted' 'FORGE_COOP_DELAY_READY'
        }
        $newClients = foreach ($case in $cases) {
            $name = $case.name + '-restarted'
            $config = Join-Path $workPath "$name.json"
            $steps = @()
            $extraTime = 0
            if ($VerifyPositionCheckpoint) {
                $original = @($hostReport,$guestReport)[$case.seat]
                $pickup = $original.events | Where-Object kind -eq 'pickup'
                $steps += @{
                    type='MoveTo'; at_ms=400
                    position_xz=@($pickup.local[0],$pickup.local[2])
                }
                $extraTime = 1200
            }
            $steps += @(
                @{type='Pickup'; at_ms=($case.pickup_at + $extraTime)}
                @{type='Capture'; at_ms=(3400 + $extraTime)}
                @{type='Exit'; at_ms=(4100 + $extraTime)}
            )
            $clientSettings = @{
                address=$address; seat=$case.seat; key=$keys[$case.seat]
                replay=@{
                    report=(Join-Path $evidencePath "$name-report.json")
                    capture=(Join-Path $evidencePath "$name.png")
                    steps=$steps
                }
            }
            if ($Quic) { $clientSettings.quic_certificate = $certificate }
            $clientSettings | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $config -Encoding utf8NoBOM
            $entry = Start-Module '--coop-client' $config $name $false
            $processes += $entry
            $entry
        }
        foreach ($entry in $newClients) { Wait-Client $entry }
        if ($NetworkProfile) { $networkRuns += Complete-ProfileRelay $relay 'relay-restarted' }
        $restartedReports = foreach ($case in $cases) {
            $name = $case.name + '-restarted'
            $report = Get-Content -LiteralPath (Join-Path $evidencePath "$name-report.json") -Raw | ConvertFrom-Json
            $joined = @($report.events | Where-Object kind -eq 'join')
            $pickup = @($report.events | Where-Object kind -eq 'pickup')
            $expected = $checkpoint.session.state.actors.($checkpoint.roster[$case.seat]).position
            if (-not (Test-Path -LiteralPath (Join-Path $evidencePath "$name.png") -PathType Leaf) -or
                $report.joins -ne 1 -or $joined.Count -ne 1 -or $pickup.Count -ne 1 -or $pickup[0].accepted -or
                $joined[0].taken -ne 1 -or $joined[0].inventory[0] -ne 1 -or $joined[0].inventory[1] -ne 0 -or
                [Math]::Abs($joined[0].local[0]-$expected.x) -gt 0.1 -or
                [Math]::Abs($joined[0].local[2]-$expected.z) -gt 0.1) {
                throw "Le client $name a trouvé un état de reprise inattendu."
            }
            $report
        }
        $after = (Get-Content -LiteralPath $save -Raw | ConvertFrom-Json).checkpoint
        if ($after.session.state.sequence -ne 1 -or $after.session.state.receipts.Count -ne 1) {
            throw 'Le ramassage a été appliqué une deuxième fois.'
        }
        $afterHash = (Get-FileHash -LiteralPath $save).Hash.ToLowerInvariant()
        $afterProof = Join-Path $evidencePath 'campaign-after-restart.json'
        Copy-Item -LiteralPath $save -Destination $afterProof
        if ((Get-FileHash -LiteralPath $afterProof).Hash -ne $afterHash) { throw 'La copie de la campagne reprise a divergé.' }
        $restart = @{
            first_server_pid=$server.Id; restored_server_pid=$nextServer.Process.Id
            clients=@($restartedReports.pid); killed_after_acknowledgements=$true
            competing_writer_refused=$true; interrupted_write_preserved=$true
            before_sha256=$beforeHash; after_sha256=$afterHash
            durable_successes=1; replayed_pickups_refused=2
            position_checkpoint=$positionCheckpoint
        }
    }
    $files = @(Get-ChildItem -LiteralPath $evidencePath -File | ForEach-Object {
        @{name=$_.Name; bytes=$_.Length; sha256=(Get-FileHash -LiteralPath $_.FullName).Hash.ToLowerInvariant()}
    })
    [ordered]@{
        schema='forge.gate8.installed-cooperative-replay.v1'
        utc=[DateTime]::UtcNow.ToString('o')
        runtime_sha256=$launch.executable_sha256
        replay_sha256=(Get-FileHash -LiteralPath $PSCommandPath).Hash.ToLowerInvariant()
        module_manifest_sha256=$launch.package_manifest_sha256
        server_pid=$server.Id
        client_pids=@($hostReport.pid,$guestReport.pid)
        transport=if ($NetworkProfile) {'QUIC loopback, motion datagrams and reliable stream, seeded UDP profile'}
            elseif ($Quic -and $AddedRoundTripMs -gt 0) {'QUIC loopback, motion datagrams and reliable stream, constant UDP delay'}
            elseif ($Quic) {'QUIC loopback, motion datagrams and reliable stream'}
            elseif ($AddedRoundTripMs -gt 0) {'TCP loopback through constant stream delay'}
            else {'TCP loopback'}
        added_stream_round_trip_ms=if ($Quic) {0} else {$AddedRoundTripMs}
        added_datagram_round_trip_ms=if ($NetworkProfile) {$networkRuns[0].configured_added_rtt_ms}
            elseif ($Quic) {$AddedRoundTripMs} else {0}
        network_profiles=$networkRuns
        delay_relay_sha256=if ($useRelay) {
            (Get-FileHash -LiteralPath (Join-Path $PSScriptRoot 'relay_stream_delay.py')).Hash.ToLowerInvariant()
        } else {$null}
        simulation_hz=60
        graphics_profile='medium'
        pickup_winners=1
        pickup_refusals=1
        resumed_host_inventory=$resume[0].inventory[0]
        restart=$restart
        measurements=$summaries
        local_corrections=@($hostReport,$guestReport | ForEach-Object { Measure-LocalCorrections $_ })
        quic_motion_confirmations=if ($Quic) {
            @($hostReport,$guestReport | ForEach-Object { Measure-QuicConfirmation $_ })
        } else { @() }
        files=$files
    } | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath (Join-Path $evidencePath 'result.json') -Encoding utf8NoBOM
    Get-Content -LiteralPath (Join-Path $evidencePath 'result.json')
} finally {
    foreach ($entry in $processes) {
        if (-not $entry.Process.HasExited) { $entry.Process.Kill() }
        $entry.Process.WaitForExit()
        foreach ($task in $entry.Tasks) { $null = $task.GetAwaiter().GetResult() }
        foreach ($file in $entry.Files) { $file.Dispose() }
        $entry.Process.Dispose()
    }
    foreach ($name in 'server.json','hote.json','invite.json','hote-restarted.json','invite-restarted.json') {
        $path = Join-Path $workPath $name
        if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path }
    }
}
