# Independent multi-node container rehearsal (spec 473).
#
# Starts disposable PostgreSQL, Redis, two or more independent server
# containers and a shared content volume. Exercises startup validation,
# cross-node auth/pages/CRDT/media, backup and restore, failure injection and
# rolling container replacement. Requires Docker; leaves no containers,
# network or volumes behind.

param(
    [string]$Image = "ion-of-notes-server:multi-local",
    [string]$PostgresImage = "postgres:16-alpine",
    [string]$RedisImage = "redis:7-alpine",
    [int]$TimeoutSec = 120,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Push-Location $root
$suffix = [guid]::NewGuid().ToString("N").Substring(0, 8)
$network = "ion-mn-net-$suffix"
$pg = "ion-mn-pg-$suffix"
$pgRestored = "ion-mn-pg-restore-$suffix"
$redis = "ion-mn-redis-$suffix"
$nodeA = "ion-mn-a-$suffix"
$nodeB = "ion-mn-b-$suffix"
$nodeA2 = "ion-mn-a2-$suffix"
$nodeB2 = "ion-mn-b2-$suffix"
$content = "ion-mn-content-$suffix"
$contentRestored = "ion-mn-content-restore-$suffix"
$backup = "ion-mn-backup-$suffix"
$imageNext = "$Image-next"
$password = "multi-smoke-password"
$ownerPassword = "multi-owner-secret"
$ownerEmail = "owner@workspace.local"
$database = "ion_multi"
$portA = Get-Random -Minimum 28000 -Maximum 30000
$portB = $portA + 1
$summaryPath = Join-Path $root "target/multi-node"
$summaryFile = Join-Path $summaryPath "summary.json"
$createdContainers = [System.Collections.Generic.List[string]]::new()
$createdVolumes = [System.Collections.Generic.List[string]]::new()
$createdVolumes.Add($content)
$createdVolumes.Add($contentRestored)
$createdVolumes.Add($backup)
$scenarios = [ordered]@{}

function Fail([string]$message) {
    Write-Host "MULTI-NODE SMOKE FAILED: $message" -ForegroundColor Red
    throw $message
}

function Note([string]$name, [string]$value = "passed") {
    $scenarios[$name] = $value
    Write-Host "[$name] $value" -ForegroundColor Green
}

function Wait-Container([string]$name, [string[]]$command, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        & docker exec $name @command 2>$null | Out-Null
        if ($LASTEXITCODE -eq 0) { return }
        Start-Sleep -Milliseconds 500
    }
    Fail "$name did not become ready"
}

function Wait-HttpOk([string]$url, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $last = ""
    while ((Get-Date) -lt $deadline) {
        try {
            $response = Invoke-WebRequest -Uri $url -TimeoutSec 3 -SkipHttpErrorCheck
            $last = "$($response.StatusCode) $($response.Content)"
            if ($response.StatusCode -eq 200) { return $response }
        } catch {
            $last = $_.Exception.Message
        }
        Start-Sleep -Milliseconds 500
    }
    Fail "$url did not become ready: $last"
}

function Start-Tracked([string]$name, [string[]]$arguments) {
    & docker run -d --name $name @arguments | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not start container $name" }
    if (-not $createdContainers.Contains($name)) { $createdContainers.Add($name) }
}

function Start-Node(
    [string]$name,
    [string]$nodeId,
    [int]$port,
    [string]$pgHost,
    [string]$contentVolume,
    [string]$serverImage
) {
    $envArgs = @(
        "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
        "-e", "ION_OF_NOTES_NODE_ID=$nodeId",
        "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
        "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
        "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
        "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
        "-e", "ION_OF_NOTES_SHARED_CONTENT_DIR=/shared-content",
        "-e", "ION_OF_NOTES_POSTGRES_URL=postgres://postgres:${password}@${pgHost}:5432/${database}",
        "-e", "ION_OF_NOTES_REDIS_URL=redis://${redis}:6379",
        "-e", "ION_OF_NOTES_OWNER_PASSWORD=$ownerPassword",
        "-e", "ION_OF_NOTES_CLUSTER_MAINTENANCE_INTERVAL_SECS=1",
        "-e", "ION_OF_NOTES_WEBHOOK_INTERVAL_SECS=1",
        "-e", "ION_OF_NOTES_CLUSTER_LEASE_TTL_MS=2000"
    )
    $runArgs = @("--network", $network, "-p", "127.0.0.1:${port}:8787",
        "-v", "${contentVolume}:/shared-content") + $envArgs + @($serverImage, "--serve", "0.0.0.0:8787")
    Start-Tracked $name $runArgs
}

function Invoke-Json(
    [string]$method,
    [string]$url,
    [string]$token = "",
    $body = $null,
    [switch]$versioned
) {
    $headers = @{}
    if ($token) { $headers["Authorization"] = "Bearer $token" }
    if ($versioned) { $headers["Ion-Of-Notes-Version"] = "2026-11-08" }
    $parameters = @{
        Method = $method
        Uri = $url
        Headers = $headers
        SkipHttpErrorCheck = $true
        TimeoutSec = 30
    }
    if ($null -ne $body) {
        $parameters["ContentType"] = "application/json"
        $parameters["Body"] = ($body | ConvertTo-Json -Depth 50 -Compress)
    }
    $response = Invoke-WebRequest @parameters
    $json = $null
    if ($response.Content) {
        try { $json = $response.Content | ConvertFrom-Json } catch { $json = $null }
    }
    [pscustomobject]@{ Status = [int]$response.StatusCode; Body = $response.Content; Json = $json }
}

function Invoke-Binary(
    [string]$method,
    [string]$url,
    [string]$token,
    [byte[]]$bytes = $null,
    [string]$contentType = "application/octet-stream",
    [string]$range = ""
) {
    $client = [System.Net.Http.HttpClient]::new()
    try {
        $request = [System.Net.Http.HttpRequestMessage]::new(
            [System.Net.Http.HttpMethod]::new($method.ToUpperInvariant()), $url)
        $request.Headers.TryAddWithoutValidation("Authorization", "Bearer $token") | Out-Null
        if ($url.Contains("/api/v2/")) {
            $request.Headers.TryAddWithoutValidation("Ion-Of-Notes-Version", "2026-11-08") | Out-Null
        }
        if ($range) {
            $request.Headers.TryAddWithoutValidation("Range", $range) | Out-Null
        }
        if ($null -ne $bytes) {
            $request.Content = [System.Net.Http.ByteArrayContent]::new($bytes)
            $request.Content.Headers.ContentType =
                [System.Net.Http.Headers.MediaTypeHeaderValue]::new($contentType)
        }
        $response = $client.SendAsync($request).GetAwaiter().GetResult()
        $body = $response.Content.ReadAsByteArrayAsync().GetAwaiter().GetResult()
        [pscustomobject]@{ Status = [int]$response.StatusCode; Bytes = $body }
    } finally {
        $client.Dispose()
    }
}

function Login([string]$base, [string]$passwordValue) {
    $response = Invoke-Json -method "Post" -url "$base/api/v2/auth/login" `
        -body @{ email = $ownerEmail; password = $passwordValue } -versioned
    if ($response.Status -ne 200) { Fail "login failed: $($response.Status) $($response.Body)" }
    $response.Json.data.token
}

function Assert-StartupFails(
    [string]$label,
    [hashtable]$environment,
    [string]$pgHost,
    [string]$contentVolume
) {
    $name = "ion-mn-fail-$($label)-$suffix"
    $dockerArgs = @("--network", $network, "-v", "${contentVolume}:/shared-content")
    foreach ($key in $environment.Keys) {
        $dockerArgs += @("-e", "$key=$($environment[$key])")
    }
    $dockerArgs += @($Image, "--serve", "0.0.0.0:8787")
    Start-Tracked $name $dockerArgs
    $deadline = (Get-Date).AddSeconds(20)
    $state = ""
    while ((Get-Date) -lt $deadline) {
        $state = (& docker inspect -f "{{.State.Status}}" $name 2>$null)
        if ($state -eq "exited") { break }
        Start-Sleep -Milliseconds 300
    }
    if ($state -ne "exited") {
        Fail "startup validation '$label' did not exit (status $state)"
    }
    $exitCode = [int](& docker inspect -f "{{.State.ExitCode}}" $name)
    $logs = (& docker logs $name 2>&1 | Out-String).Trim()
    if ($exitCode -eq 0) { Fail "startup validation '$label' exited successfully: $logs" }
    Note "startup-rejects-$label" "exit ${exitCode}: $($logs -replace '\s+', ' ')"
}

function Get-DbScalar([string]$pgHost, [string]$sql) {
    $value = & docker exec $pgHost psql -U postgres -d $database -t -A -c $sql
    if ($LASTEXITCODE -ne 0) { Fail "psql query failed: $sql" }
    ($value | Select-Object -First 1).Trim()
}

function Db-Exec([string]$pgHost, [string]$sql) {
    & docker exec $pgHost psql -U postgres -d $database -v ON_ERROR_STOP=1 -c $sql | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "psql execute failed: $sql" }
}

function Wait-DbValue(
    [string]$description,
    [string]$pgHost,
    [string]$sql,
    [scriptblock]$predicate,
    [int]$seconds = 30
) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $last = ""
    while ((Get-Date) -lt $deadline) {
        try { $last = Get-DbScalar $pgHost $sql } catch { $last = "" }
        if (& $predicate $last) { return $last }
        Start-Sleep -Milliseconds 300
    }
    Fail "$description did not recover: $last"
}

function Backup-Cluster([string]$label, [string]$pgHost, [string]$contentVolume) {
    $dumpName = "$label.sql"
    $contentName = "$label-content.tgz"
    & docker run --rm --network $network --user 0 -v "${backup}:/backup" `
        -e "PGPASSWORD=$password" --entrypoint sh $PostgresImage `
        -c "pg_dump -h $pgHost -U postgres -d $database -f /backup/$dumpName" | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "database backup $label failed" }
    & docker run --rm --user 0 -v "${contentVolume}:/content:ro" -v "${backup}:/backup" `
        --entrypoint tar $PostgresImage czf "/backup/$contentName" -C /content . | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "content backup $label failed" }
    $sizes = & docker run --rm --user 0 -v "${backup}:/backup" --entrypoint stat $PostgresImage `
        -c "%n:%s" "/backup/$dumpName" "/backup/$contentName"
    if ($LASTEXITCODE -ne 0) { Fail "backup artifacts missing for $label" }
    Note "backup-$label" (($sizes | Out-String).Trim() -replace "`r?`n", ", ")
}

try {
    & docker network create $network | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not create network" }
    foreach ($volume in $createdVolumes) {
        & docker volume create $volume | Out-Null
        if ($LASTEXITCODE -ne 0) { Fail "could not create volume $volume" }
    }

    if (-not $SkipBuild) {
        & docker build --build-arg ION_SERVER_FEATURES=external -t $Image .
        if ($LASTEXITCODE -ne 0) { Fail "external image build failed" }
    }
    $imageId = (& docker image inspect -f "{{.Id}}" $Image).Trim()
    & docker tag $Image $imageNext | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not tag rolling image" }

    # Shared content volume must be writable by the server UID.
    & docker run --rm --user 0 --entrypoint chown -v "${content}:/content" $Image `
        -R 10001:10001 /content | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not prepare shared content volume" }

    Start-Tracked $pg @("--network", $network, "-e", "POSTGRES_PASSWORD=$password",
        "-e", "POSTGRES_DB=$database", $PostgresImage)
    Start-Tracked $redis @("--network", $network, $RedisImage)
    Wait-Container $pg @("pg_isready", "-h", "127.0.0.1", "-U", "postgres") $TimeoutSec
    Wait-Container $redis @("redis-cli", "ping") $TimeoutSec
    $pgVersion = Get-DbScalar $pg "SHOW server_version"
    $redisVersion = (& docker exec $redis redis-cli INFO server | Select-String "redis_version").ToString().Trim()
    Note "services" "PostgreSQL $pgVersion, $redisVersion"

    $baseEnvironment = @{
        ION_OF_NOTES_DEPLOYMENT_MODE = "multi-node-self-hosted"
        ION_OF_NOTES_DATABASE_BACKEND = "postgres"
        ION_OF_NOTES_MEDIA_BACKEND = "shared"
        ION_OF_NOTES_REALTIME_BACKEND = "shared"
        ION_OF_NOTES_WORKER_BACKEND = "shared"
        ION_OF_NOTES_SHARED_CONTENT_DIR = "/shared-content"
        ION_OF_NOTES_POSTGRES_URL = "postgres://postgres:${password}@${pg}:5432/${database}"
        ION_OF_NOTES_REDIS_URL = "redis://${redis}:6379"
        ION_OF_NOTES_OWNER_PASSWORD = $ownerPassword
        ION_OF_NOTES_NODE_ID = "fail-node"
    }
    $missingNode = $baseEnvironment.Clone(); $missingNode.Remove("ION_OF_NOTES_NODE_ID")
    Assert-StartupFails "missing-node-id" $missingNode $pg $content
    $missingRedis = $baseEnvironment.Clone(); $missingRedis.Remove("ION_OF_NOTES_REDIS_URL")
    Assert-StartupFails "missing-redis-url" $missingRedis $pg $content
    $localMedia = $baseEnvironment.Clone(); $localMedia["ION_OF_NOTES_MEDIA_BACKEND"] = "local"
    Assert-StartupFails "local-media" $localMedia $pg $content

    Start-Node $nodeA "node-a" $portA $pg $content $Image
    Wait-HttpOk "http://127.0.0.1:$portA/ready" $TimeoutSec | Out-Null
    Start-Node $nodeB "node-b" $portB $pg $content $Image
    Wait-HttpOk "http://127.0.0.1:$portB/ready" $TimeoutSec | Out-Null
    $baseA = "http://127.0.0.1:$portA"
    $baseB = "http://127.0.0.1:$portB"
    Note "startup-two-nodes" "ready on ports $portA/$portB"

    $token = Login $baseA $ownerPassword
    $cross = Invoke-Json -method "Get" -url "$baseB/api/pages" -token $token
    if ($cross.Status -ne 200) { Fail "node B rejected node A session: $($cross.Status) $($cross.Body)" }
    $logout = Invoke-Json -method "Post" -url "$baseA/api/v2/auth/logout" -token $token -versioned
    if ($logout.Status -ne 200) { Fail "logout failed: $($logout.Status) $($logout.Body)" }
    $revoked = Invoke-Json -method "Get" -url "$baseB/api/pages" -token $token
    if ($revoked.Status -ne 401) { Fail "node B accepted revoked session: $($revoked.Status)" }
    $token = Login $baseB $ownerPassword
    Note "cross-node-auth" "node A session used on B, revoke on A rejected on B"

    $created = Invoke-Json -method "Post" -url "$baseA/api/pages" -token $token `
        -body @{ title = "From node A"; icon = "A"; parent = $null }
    if ($created.Status -ne 201) { Fail "create page on A failed: $($created.Status) $($created.Body)" }
    $page = $created.Json.data
    $pageId = $page.id
    $readB = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($readB.Status -ne 200 -or $readB.Json.data.title -ne "From node A") {
        Fail "node B did not read page created on A: $($readB.Status) $($readB.Body)"
    }
    $edited = $readB.Json.data
    $edited.title = "Edited on node B"
    $patchB = Invoke-Json -method "Patch" -url "$baseB/api/pages/$pageId" -token $token -body $edited
    if ($patchB.Status -ne 200) { Fail "edit page on B failed: $($patchB.Status) $($patchB.Body)" }
    $readA = Invoke-Json -method "Get" -url "$baseA/api/pages/$pageId" -token $token
    if ($readA.Json.data.title -ne "Edited on node B") {
        Fail "node A did not read edit from B: $($readA.Status) $($readA.Body)"
    }
    Note "cross-node-pages" "create on A, edit on B, read exact title on A"

    # Authoritative CRDT document seeded on B, REST replacement on A.
    $syncB = Invoke-Json -method "Post" -url "$baseB/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home" } -versioned
    if ($syncB.Status -ne 200) { Fail "node B CRDT seed failed: $($syncB.Status) $($syncB.Body)" }
    $homeResponse = Invoke-Json -method "Get" -url "$baseA/api/pages/p-home" -token $token
    $homeData = $homeResponse.Json.data
    $homeData.title = "REST changed without origin"
    $patchHome = Invoke-Json -method "Patch" -url "$baseA/api/v2/pages/p-home" -token $token `
        -body $homeData -versioned
    if ($patchHome.Status -ne 200) { Fail "v2 page replacement on A failed: $($patchHome.Status) $($patchHome.Body)" }
    $syncA = Invoke-Json -method "Post" -url "$baseA/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    $syncB2 = Invoke-Json -method "Post" -url "$baseB/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    if ($syncA.Status -ne 200 -or $syncB2.Status -ne 200) {
        Fail "CRDT sync after REST replacement failed: $($syncA.Status)/$($syncB2.Status)"
    }
    if ($syncA.Json.data.state_vector -ne $syncB2.Json.data.state_vector) {
        Fail "CRDT state vectors diverged after REST replacement"
    }
    Note "authoritative-crdt-replacement" "REST replacement on A converged with B-seeded document"

    # Shared media upload on A, range and full reads on B.
    $videoLength = 2500000
    $video = New-Object byte[] $videoLength
    [System.Security.Cryptography.RandomNumberGenerator]::Fill($video)
    $header = [byte[]](0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d, 0x00, 0x00, 0x02, 0x00, 0x69, 0x73, 0x6f, 0x6d, 0x69, 0x73, 0x6f, 0x32)
    [Array]::Copy($header, 0, $video, 0, $header.Length)
    $upload = Invoke-Binary -method "Post" -url "$baseA/api/v2/media/video?page_id=p-home" `
        -token $token -bytes $video -contentType "video/mp4"
    if ($upload.Status -ne 201) {
        Fail "video upload failed: $($upload.Status) $([Text.Encoding]::UTF8.GetString($upload.Bytes))"
    }
    $uploadId = ([Text.Encoding]::UTF8.GetString($upload.Bytes) | ConvertFrom-Json).data.id
    $syncWorkspace = Invoke-Json -method "Get" -url "$baseB/api/v2/workspace" -token $token -versioned
    if ($syncWorkspace.Status -ne 200) { Fail "node B workspace sync failed" }
    $rangeStart = 1048576
    $rangeEnd = $rangeStart + 4095
    $range = Invoke-Binary -method "Get" -url "$baseB/api/v2/media/blob/$uploadId" `
        -token $token -range "bytes=$rangeStart-$rangeEnd"
    if ($range.Status -ne 206) { Fail "node B range read failed: $($range.Status)" }
    if ($range.Bytes.Length -ne 4096) { Fail "range length mismatch: $($range.Bytes.Length)" }
    for ($i = 0; $i -lt $range.Bytes.Length; $i++) {
        if ($range.Bytes[$i] -ne $video[$rangeStart + $i]) {
            Fail "range byte mismatch at offset $i"
        }
    }
    $fullRead = Invoke-Binary -method "Get" -url "$baseB/api/v2/media/blob/$uploadId" -token $token
    if ($fullRead.Status -ne 200 -or $fullRead.Bytes.Length -ne $videoLength) {
        Fail "node B full media read failed: $($fullRead.Status) $($fullRead.Bytes.Length)"
    }
    for ($i = 0; $i -lt $videoLength; $i++) {
        if ($fullRead.Bytes[$i] -ne $video[$i]) { Fail "full media byte mismatch at $i" }
    }
    $videoHash = [Convert]::ToHexString(
        [System.Security.Cryptography.SHA256]::HashData($video)
    ).ToLowerInvariant()
    $storedFiles = (& docker run --rm --user 0 -v "${content}:/content:ro" --entrypoint sh `
        $PostgresImage -c "find /content -type f | wc -l").Trim()
    Note "bounded-media-range" "2.5 MiB upload on A, 206 range and full bytes on B, digest $videoHash, files $storedFiles"

    Backup-Cluster "first" $pg $content
    # Quiesce writers and restore into fresh database/content volumes.
    & docker stop $nodeA $nodeB | Out-Null
    Start-Tracked $pgRestored @("--network", $network, "-e", "POSTGRES_PASSWORD=$password",
        "-e", "POSTGRES_DB=$database", $PostgresImage)
    Wait-Container $pgRestored @("pg_isready", "-h", "127.0.0.1", "-U", "postgres") $TimeoutSec
    & docker run --rm --network $network --user 0 -v "${backup}:/backup" `
        -e "PGPASSWORD=$password" --entrypoint psql $PostgresImage `
        -h $pgRestored -U postgres -d $database -v ON_ERROR_STOP=1 -f /backup/first.sql | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "database restore failed" }
    & docker run --rm --user 0 --entrypoint chown -v "${contentRestored}:/content" $Image `
        -R 10001:10001 /content | Out-Null
    & docker run --rm --user 0 -v "${contentRestored}:/content" -v "${backup}:/backup" `
        --entrypoint tar $PostgresImage xzf /backup/first-content.tgz -C /content | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "content restore failed" }
    & docker run --rm --user 0 --entrypoint chown -v "${contentRestored}:/content" $Image `
        -R 10001:10001 /content | Out-Null
    & docker rm -f $nodeA $nodeB | Out-Null
    Start-Node $nodeA "node-a" $portA $pgRestored $contentRestored $Image
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Start-Node $nodeB "node-b" $portB $pgRestored $contentRestored $Image
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $token = Login $baseA $ownerPassword
    $restoredPage = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($restoredPage.Status -ne 200 -or $restoredPage.Json.data.title -ne "Edited on node B") {
        Fail "restored page mismatch: $($restoredPage.Status) $($restoredPage.Body)"
    }
    $restoredRange = Invoke-Binary -method "Get" -url "$baseB/api/v2/media/blob/$uploadId" `
        -token $token -range "bytes=$rangeStart-$rangeEnd"
    if ($restoredRange.Status -ne 206 -or $restoredRange.Bytes.Length -ne 4096) {
        Fail "restored media range failed: $($restoredRange.Status)"
    }
    for ($i = 0; $i -lt $restoredRange.Bytes.Length; $i++) {
        if ($restoredRange.Bytes[$i] -ne $video[$rangeStart + $i]) {
            Fail "restored media byte mismatch at $i"
        }
    }
    $postRecovery = $restoredPage.Json.data
    $postRecovery.title = "After restore edit"
    $recoveryPatch = Invoke-Json -method "Patch" -url "$baseA/api/pages/$pageId" -token $token -body $postRecovery
    if ($recoveryPatch.Status -ne 200) { Fail "post-recovery edit failed: $($recoveryPatch.Status)" }
    $recoveryReadB = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($recoveryReadB.Json.data.title -ne "After restore edit") {
        Fail "post-recovery cross-node read failed"
    }
    Note "backup-restore" "fresh PostgreSQL/content restored page, media range and post-recovery edit across nodes"

    & docker stop $nodeA $nodeB | Out-Null
    # Content source is the restored volume now; back it up directly.
    Backup-Cluster "second" $pgRestored $contentRestored
    & docker start $nodeA $nodeB | Out-Null
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $token = Login $baseA $ownerPassword
    $secondRead = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($secondRead.Json.data.title -ne "After restore edit") {
        Fail "second restart lost post-recovery edit"
    }
    Note "second-backup-restart" "second backup captured, restart preserved post-recovery edit"

    # Failure injection: Redis outage fails readiness and recovers.
    & docker stop $redis | Out-Null
    $readyDown = $false
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $response = Invoke-WebRequest -Uri "$baseA/ready" -SkipHttpErrorCheck -TimeoutSec 5
        if ($response.StatusCode -eq 503) { $readyDown = $true; break }
        Start-Sleep -Milliseconds 300
    }
    if (-not $readyDown) { Fail "Redis outage did not make /ready fail closed" }
    & docker start $redis | Out-Null
    Wait-Container $redis @("redis-cli", "ping") $TimeoutSec
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Note "redis-outage" "readiness returned 503 while Redis stopped and recovered after restart"

    # Failure injection: node B restart recovers acknowledged edit from A.
    & docker stop $nodeB | Out-Null
    $whileDown = $secondRead.Json.data
    $whileDown.title = "Edited while node B stopped"
    $downPatch = Invoke-Json -method "Patch" -url "$baseA/api/pages/$pageId" -token $token -body $whileDown
    if ($downPatch.Status -ne 200) { Fail "write on A while B stopped failed: $($downPatch.Status)" }
    & docker start $nodeB | Out-Null
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $recoveredB = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($recoveredB.Json.data.title -ne "Edited while node B stopped") {
        Fail "restarted node B did not recover edit from A"
    }
    Note "node-restart" "write on A while B stopped recovered after B restart"

    # Failure injection: malformed cluster event triggers resync, later reads work.
    $workspaceId = Get-DbScalar $pgRestored "SELECT workspace_id FROM cluster_event_sequences LIMIT 1"
    $nextSeq = [int64](Get-DbScalar $pgRestored "SELECT COALESCE(MAX(last_seq),0)+1 FROM cluster_event_sequences WHERE workspace_id='$workspaceId'")
    $sql = "BEGIN; UPDATE cluster_event_sequences SET last_seq = $nextSeq WHERE workspace_id = '$workspaceId'; INSERT INTO cluster_events (workspace_id, seq, publication_id, event_json) VALUES ('$workspaceId', $nextSeq, NULL, '{""kind"":""crdt_update"",""node_id"":""node-x"",""page_id"":""p-home"",""update"":""!!!""}'); COMMIT;"
    & docker exec $pgRestored psql -U postgres -d $database -v ON_ERROR_STOP=1 -c $sql | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not inject malformed cluster event" }
    Start-Sleep -Milliseconds 1500
    $afterMalformed = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($afterMalformed.Status -ne 200) {
        # One retry is allowed while reset recovery completes.
        Start-Sleep -Milliseconds 1500
        $afterMalformed = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    }
    if ($afterMalformed.Status -ne 200) {
        Fail "node B did not recover from malformed cluster event: $($afterMalformed.Status) $($afterMalformed.Body)"
    }
    $logB = (& docker logs $nodeB 2>&1 | Out-String)
    if ($logB -notmatch "InvalidEvent|invalid cluster event|cluster event pull failed") {
        Fail "node B logs do not show malformed event handling"
    }
    Note "malformed-event" "invalid CRDT event triggered reset recovery and node B resumed reads"

    # Failure injection: PostgreSQL outage fails closed and recovers.
    & docker stop $pgRestored | Out-Null
    $apiDown = $false
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $response = Invoke-Json -method "Get" -url "$baseA/api/v2/workspace" -token $token -versioned
        if ($response.Status -eq 503) { $apiDown = $true; break }
        Start-Sleep -Milliseconds 300
    }
    if (-not $apiDown) { Fail "PostgreSQL outage did not fail closed with 503" }
    $readyDown = (Invoke-WebRequest -Uri "$baseA/ready" -SkipHttpErrorCheck -TimeoutSec 10).StatusCode
    if ($readyDown -ne 503) { Fail "PostgreSQL outage did not make /ready return 503 (got $readyDown)" }
    & docker start $pgRestored | Out-Null
    Wait-Container $pgRestored @("pg_isready", "-h", "127.0.0.1", "-U", "postgres") $TimeoutSec
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $token = Login $baseA $ownerPassword
    $afterDb = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($afterDb.Status -ne 200 -or $afterDb.Json.data.title -ne "Edited while node B stopped") {
        Fail "cluster did not recover page after PostgreSQL restart: $($afterDb.Status) $($afterDb.Body)"
    }
    Note "postgres-outage" "API and readiness returned 503, then recovered with pooled connection replacement"

    # Periodic maintenance recovers a durable deferred ownership cleanup and
    # prunes an expired publication identity while protecting pending work.
    Db-Exec $pgRestored "INSERT INTO cluster_workspace_leases (workspace_id, owner, token, expires_at_ms, revision) VALUES ('maintenance-recovery-ws', 'dead-node', 'dead-token', 1, 0) ON CONFLICT (workspace_id) DO UPDATE SET owner = EXCLUDED.owner, token = EXCLUDED.token, expires_at_ms = 1, revision = 0; INSERT INTO cluster_deferred_ownership_cleanups (workspace_id, node_id, token, recorded_at_ms) VALUES ('maintenance-recovery-ws', 'dead-node', 'dead-token', 1) ON CONFLICT (workspace_id, token) DO NOTHING; INSERT INTO cluster_event_publications (workspace_id, publication_id, seq, recorded_at_ms) VALUES ('maintenance-recovery-ws', 'expired-publication', 1, 1) ON CONFLICT (workspace_id, publication_id) DO NOTHING"
    Wait-DbValue "deferred ownership cleanup" $pgRestored "SELECT owner || '|' || token || '|' || expires_at_ms FROM cluster_workspace_leases WHERE workspace_id = 'maintenance-recovery-ws'" { param($v) $v -eq "||0" } | Out-Null
    Wait-DbValue "durable deferred cleanup deletion" $pgRestored "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups WHERE workspace_id = 'maintenance-recovery-ws'" { param($v) $v -eq "0" } | Out-Null
    Wait-DbValue "expired publication identity prune" $pgRestored "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = 'maintenance-recovery-ws' AND publication_id = 'expired-publication'" { param($v) $v -eq "0" } | Out-Null
    Note "maintenance-recovery" "periodic maintenance cleared a deferred workspace-lease cleanup and pruned an expired publication identity"

    $webhookJob = "webhooks:$workspaceId"
    Db-Exec $pgRestored "INSERT INTO cluster_worker_leases (job_id, owner, generation, renewal_revision, expires_at_ms) VALUES ('$webhookJob', 'dead-worker', 42, 9, 1) ON CONFLICT (job_id) DO UPDATE SET owner = 'dead-worker', generation = 42, renewal_revision = 9, expires_at_ms = 1"
    $recoveredGeneration = Wait-DbValue "worker lease takeover" $pgRestored "SELECT generation FROM cluster_worker_leases WHERE job_id = '$webhookJob'" { param($v) $v -match '^[0-9]+$' -and [int]$v -gt 42 }
    $recoveredOwner = Get-DbScalar $pgRestored "SELECT owner FROM cluster_worker_leases WHERE job_id = '$webhookJob'"
    if ($recoveredOwner -eq "dead-worker") { Fail "dead worker still owns the webhook lease" }
    if (-not $recoveredOwner) { $recoveredOwner = "released" }
    Note "worker-recovery" "expired webhook worker lease reclaimed with generation $recoveredGeneration (owner $recoveredOwner)"

    # Rolling replacement: replace B while A handles writes, then replace A.
    $rolling = $afterDb.Json.data
    $rolling.title = "Written during rolling B"
    $rollingPatch = Invoke-Json -method "Patch" -url "$baseA/api/pages/$pageId" -token $token -body $rolling
    if ($rollingPatch.Status -ne 200) { Fail "write during rolling B replacement failed" }
    & docker stop $nodeB | Out-Null
    & docker rm $nodeB | Out-Null
    Start-Node $nodeB2 "node-b" $portB $pgRestored $contentRestored $imageNext
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $afterReplaceB = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($afterReplaceB.Json.data.title -ne "Written during rolling B") {
        Fail "replacement node B did not read write during replacement"
    }
    $replaceEdit = $afterReplaceB.Json.data
    $replaceEdit.title = "Edited on replacement B"
    $replacePatch = Invoke-Json -method "Patch" -url "$baseB/api/pages/$pageId" -token $token -body $replaceEdit
    if ($replacePatch.Status -ne 200) { Fail "write on replacement node B failed" }
    $checkA = Invoke-Json -method "Get" -url "$baseA/api/pages/$pageId" -token $token
    if ($checkA.Json.data.title -ne "Edited on replacement B") {
        Fail "node A did not see replacement B edit"
    }
    & docker stop $nodeA | Out-Null
    & docker rm $nodeA | Out-Null
    Start-Node $nodeA2 "node-a" $portA $pgRestored $contentRestored $imageNext
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    $checkA2 = Invoke-Json -method "Get" -url "$baseA/api/pages/$pageId" -token $token
    if ($checkA2.Json.data.title -ne "Edited on replacement B") {
        Fail "replacement node A did not read final page"
    }
    Note "rolling-replacement" "replaced node B then node A with reloaded image; acknowledged edits survived"

    $prolonged = $checkA2.Json.data
    $prolonged.title = "Acknowledged before prolonged outage"
    $preOutagePatch = Invoke-Json -method "Patch" -url "$baseA/api/pages/$pageId" -token $token -body $prolonged
    if ($preOutagePatch.Status -ne 200) { Fail "pre-outage write failed: $($preOutagePatch.Status)" }
    Db-Exec $pgRestored "INSERT INTO cluster_workspace_leases (workspace_id, owner, token, expires_at_ms, revision) VALUES ('prolonged-outage-ws', 'dead-node', 'dead-token', 1, 0) ON CONFLICT (workspace_id) DO UPDATE SET owner = EXCLUDED.owner, token = EXCLUDED.token, expires_at_ms = 1, revision = 0; INSERT INTO cluster_deferred_ownership_cleanups (workspace_id, node_id, token, recorded_at_ms) VALUES ('prolonged-outage-ws', 'dead-node', 'dead-token', 1) ON CONFLICT (workspace_id, token) DO NOTHING; INSERT INTO cluster_event_publications (workspace_id, publication_id, seq, recorded_at_ms) VALUES ('prolonged-outage-ws', 'prolonged-expired', 1, 1) ON CONFLICT (workspace_id, publication_id) DO NOTHING; INSERT INTO cluster_worker_leases (job_id, owner, generation, renewal_revision, expires_at_ms) VALUES ('$webhookJob', 'dead-worker', 100, 5, 1) ON CONFLICT (job_id) DO UPDATE SET owner = 'dead-worker', generation = 100, renewal_revision = 5, expires_at_ms = 1"
    $outageSeconds = 4
    & docker stop $nodeA2 $nodeB2 $pgRestored $redis | Out-Null
    Start-Sleep -Seconds $outageSeconds
    & docker start $redis | Out-Null
    Wait-Container $redis @("redis-cli", "ping") $TimeoutSec
    & docker start $pgRestored | Out-Null
    Wait-Container $pgRestored @("pg_isready", "-h", "127.0.0.1", "-U", "postgres") $TimeoutSec
    & docker start $nodeA2 $nodeB2 | Out-Null
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    $token = Login $baseA $ownerPassword
    $afterOutage = Invoke-Json -method "Get" -url "$baseB/api/pages/$pageId" -token $token
    if ($afterOutage.Status -ne 200 -or $afterOutage.Json.data.title -ne "Acknowledged before prolonged outage") {
        Fail "prolonged outage lost acknowledged edit: $($afterOutage.Status) $($afterOutage.Body)"
    }
    $afterOutageEdit = $afterOutage.Json.data
    $afterOutageEdit.title = "Written after prolonged outage"
    $postOutagePatch = Invoke-Json -method "Patch" -url "$baseB/api/pages/$pageId" -token $token -body $afterOutageEdit
    if ($postOutagePatch.Status -ne 200) { Fail "post-outage write failed: $($postOutagePatch.Status)" }
    $afterOutageA = Invoke-Json -method "Get" -url "$baseA/api/pages/$pageId" -token $token
    if ($afterOutageA.Status -ne 200 -or $afterOutageA.Json.data.title -ne "Written after prolonged outage") {
        Fail "post-outage cross-node read failed"
    }
    Wait-DbValue "prolonged outage deferred cleanup" $pgRestored "SELECT COUNT(*) FROM cluster_deferred_ownership_cleanups WHERE workspace_id = 'prolonged-outage-ws'" { param($v) $v -eq "0" } | Out-Null
    Wait-DbValue "prolonged outage publication prune" $pgRestored "SELECT COUNT(*) FROM cluster_event_publications WHERE workspace_id = 'prolonged-outage-ws' AND publication_id = 'prolonged-expired'" { param($v) $v -eq "0" } | Out-Null
    Wait-DbValue "prolonged outage worker takeover" $pgRestored "SELECT generation FROM cluster_worker_leases WHERE job_id = '$webhookJob'" { param($v) $v -match '^[0-9]+$' -and [int]$v -gt 100 } | Out-Null
    Note "prolonged-outage" "both nodes, PostgreSQL and Redis stopped for $outageSeconds seconds; acknowledged edit and post-outage write survived, maintenance and worker leases recovered"

    New-Item -ItemType Directory -Force -Path $summaryPath | Out-Null
    & docker logs $nodeA2 *> (Join-Path $summaryPath "node-a.log")
    & docker logs $nodeB2 *> (Join-Path $summaryPath "node-b.log")
    $summary = [ordered]@{
        status = "passed"
        recorded_at = (Get-Date).ToUniversalTime().ToString("o")
        image = $Image
        image_id = $imageId
        postgres_version = $pgVersion
        redis_version = $redisVersion
        node_a_port = $portA
        node_b_port = $portB
        workspace_id = $workspaceId
        maintenance_interval_secs = 1
        lease_ttl_ms = 2000
        prolonged_outage_seconds = 4
        page_id = $pageId
        media_id = $uploadId
        media_sha256 = $videoHash
        scenarios = $scenarios
    }
    $summary | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 $summaryFile
    Write-Host "MULTI-NODE SMOKE PASSED" -ForegroundColor Green
} finally {
    foreach ($name in $createdContainers) {
        & docker rm -f $name 2>$null | Out-Null
    }
    & docker network rm $network 2>$null | Out-Null
    foreach ($volume in @($content, $contentRestored, $backup)) {
        & docker volume rm $volume 2>$null | Out-Null
    }
    & docker image rm $imageNext 2>$null | Out-Null
    Pop-Location
}
