# Independent cross-version rolling migration rehearsal (spec 474).
#
# Builds the previous N server image from a detached git worktree (schema v6)
# and the next N+1 image from the current tree (schema v7), then runs two v6
# nodes, replaces one node at a time, exercises mixed-version writes/CRDT/media
# and verifies that the old image refuses the migrated schema. Requires Docker
# and a local git checkout; removes its containers, network, volumes, worktree
# and built images on exit.

param(
    [string]$PreviousRef = "b3c920e",
    [string]$PreviousImage = "ion-of-notes-server:rolling-prev",
    [string]$NextImage = "ion-of-notes-server:rolling-next",
    [string]$PostgresImage = "postgres:16-alpine",
    [string]$RedisImage = "redis:7-alpine",
    [int]$TimeoutSec = 120,
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$suffix = [guid]::NewGuid().ToString("N").Substring(0, 8)
$network = "ion-rm-net-$suffix"
$pg = "ion-rm-pg-$suffix"
$redis = "ion-rm-redis-$suffix"
$nodeA = "ion-rm-a-$suffix"
$nodeB = "ion-rm-b-$suffix"
$oldGuard = "ion-rm-old-guard-$suffix"
$worktree = Join-Path ([IO.Path]::GetTempPath()) "ion-rolling-src-$suffix"
$password = "rolling-smoke-password"
$ownerPassword = "rolling-owner-secret"
$ownerEmail = "owner@workspace.local"
$database = "ion_rolling"
$portA = Get-Random -Minimum 28000 -Maximum 30000
$portB = $portA + 1
$summaryPath = Join-Path $root "target/rolling-migration"
$summaryFile = Join-Path $summaryPath "summary.json"
$createdContainers = [System.Collections.Generic.List[string]]::new()
$scenarios = [ordered]@{}
$worktreeAdded = $false
$builtPrevious = $false
$builtNext = $false

function Fail([string]$message) {
    Write-Host "ROLLING MIGRATION SMOKE FAILED: $message" -ForegroundColor Red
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
    [string]$serverImage
) {
    $envArgs = @(
        "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
        "-e", "ION_OF_NOTES_NODE_ID=$nodeId",
        "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
        "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
        "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
        "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
        "-e", "ION_OF_NOTES_POSTGRES_URL=postgres://postgres:${password}@${pg}:5432/${database}",
        "-e", "ION_OF_NOTES_REDIS_URL=redis://${redis}:6379",
        "-e", "ION_OF_NOTES_OWNER_PASSWORD=$ownerPassword"
    )
    $dockerArgs = @(
        "--network", $network,
        "-p", "127.0.0.1:${port}:8787"
    ) + $envArgs + @($serverImage, "--serve", "0.0.0.0:8787")
    Start-Tracked $name $dockerArgs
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

function Get-DbScalar([string]$sql) {
    $value = & docker exec $pg psql -U postgres -d $database -t -A -c $sql
    if ($LASTEXITCODE -ne 0) { Fail "psql query failed: $sql" }
    ($value | Select-Object -First 1).Trim()
}

function Assert-SchemaVersion([int]$expected) {
    $actual = [int](Get-DbScalar "SELECT MAX(version) FROM schema_migrations")
    if ($actual -ne $expected) {
        Fail "expected schema version $expected, found $actual"
    }
}

function New-VideoBytes([int]$length, [int]$seed) {
    $video = New-Object byte[] $length
    [System.Security.Cryptography.RandomNumberGenerator]::Fill($video)
    $header = [byte[]](0x00, 0x00, 0x00, 0x18, 0x66, 0x74, 0x79, 0x70, 0x69, 0x73, 0x6f, 0x6d, 0x00, 0x00, 0x02, 0x00, 0x69, 0x73, 0x6f, 0x6d, 0x69, 0x73, 0x6f, 0x32)
    [Array]::Copy($header, 0, $video, 0, $header.Length)
    $video[$header.Length] = [byte]($seed % 256)
    $video
}

function Get-Sha256([byte[]]$bytes) {
    [Convert]::ToHexString([System.Security.Cryptography.SHA256]::HashData($bytes)).ToLowerInvariant()
}

function Upload-Video([string]$base, [string]$token, [byte[]]$bytes) {
    $upload = Invoke-Binary -method "Post" -url "$base/api/v2/media/video?page_id=p-home" `
        -token $token -bytes $bytes -contentType "video/mp4"
    if ($upload.Status -ne 201) {
        Fail "video upload on $base failed: $($upload.Status) $([Text.Encoding]::UTF8.GetString($upload.Bytes))"
    }
    ([Text.Encoding]::UTF8.GetString($upload.Bytes) | ConvertFrom-Json).data.id
}

function Assert-Video([string]$base, [string]$token, [string]$uploadId, [byte[]]$bytes, [string]$label) {
    $full = Invoke-Binary -method "Get" -url "$base/api/v2/media/blob/$uploadId" -token $token
    if ($full.Status -ne 200 -or $full.Bytes.Length -ne $bytes.Length) {
        Fail "$label full media read failed on ${base}: $($full.Status) $($full.Bytes.Length)"
    }
    if ((Get-Sha256 $full.Bytes) -ne (Get-Sha256 $bytes)) {
        Fail "$label full media digest mismatch on $base"
    }
    $start = 17
    $length = 4096
    $range = Invoke-Binary -method "Get" -url "$base/api/v2/media/blob/$uploadId" `
        -token $token -range "bytes=$start-$($start + $length - 1)"
    if ($range.Status -ne 206 -or $range.Bytes.Length -ne $length) {
        Fail "$label range read failed on ${base}: $($range.Status) $($range.Bytes.Length)"
    }
    for ($i = 0; $i -lt $length; $i++) {
        if ($range.Bytes[$i] -ne $bytes[$start + $i]) {
            Fail "$label range byte mismatch on $base at offset $i"
        }
    }
}

function Assert-PageTitle([string]$base, [string]$token, [string]$pageId, [string]$expected) {
    $response = Invoke-Json -method "Get" -url "$base/api/pages/$pageId" -token $token
    if ($response.Status -ne 200 -or $response.Json.data.title -ne $expected) {
        Fail "page title mismatch on ${base}: expected '$expected', got $($response.Status) $($response.Body)"
    }
}

function Set-PageTitle([string]$base, [string]$token, [string]$pageId, [string]$title) {
    $current = Invoke-Json -method "Get" -url "$base/api/pages/$pageId" -token $token
    if ($current.Status -ne 200) { Fail "read page before update failed on $base" }
    $page = $current.Json.data
    $page.title = $title
    $patch = Invoke-Json -method "Patch" -url "$base/api/pages/$pageId" -token $token -body $page
    if ($patch.Status -ne 200) { Fail "write page on $base failed: $($patch.Status) $($patch.Body)" }
}

function Replace-Node([string]$name, [string]$nodeId, [int]$port, [string]$serverImage) {
    & docker stop $name | Out-Null
    & docker rm $name | Out-Null
    Start-Node $name $nodeId $port $serverImage
}

try {
    & docker network create $network | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail "could not create network" }

    if (-not $SkipBuild) {
        & git worktree add --detach $worktree $PreviousRef | Out-Null
        if ($LASTEXITCODE -ne 0) { Fail "could not create previous worktree at $PreviousRef" }
        $worktreeAdded = $true
        & docker build --build-arg ION_SERVER_FEATURES=external -t $PreviousImage $worktree
        if ($LASTEXITCODE -ne 0) { Fail "previous image build failed" }
        $builtPrevious = $true
        & docker build --build-arg ION_SERVER_FEATURES=external -t $NextImage .
        if ($LASTEXITCODE -ne 0) { Fail "next image build failed" }
        $builtNext = $true
    }

    $previousImageId = (& docker image inspect -f "{{.Id}}" $PreviousImage).Trim()
    $nextImageId = (& docker image inspect -f "{{.Id}}" $NextImage).Trim()
    if (-not $previousImageId -or -not $nextImageId) { Fail "missing previous or next image" }
    if ($previousImageId -eq $nextImageId) { Fail "previous and next images must differ" }
    $previousRevision = (& git rev-parse $PreviousRef).Trim()
    $currentRevision = (& git rev-parse HEAD).Trim()
    $workingTreeDirty = [bool](& git status --porcelain)

    Start-Tracked $pg @("--network", $network, "-e", "POSTGRES_PASSWORD=$password",
        "-e", "POSTGRES_DB=$database", $PostgresImage)
    Start-Tracked $redis @("--network", $network, $RedisImage)
    Wait-Container $pg @("pg_isready", "-h", "127.0.0.1", "-U", "postgres") $TimeoutSec
    Wait-Container $redis @("redis-cli", "ping") $TimeoutSec
    $pgVersion = Get-DbScalar "SHOW server_version"
    $redisVersion = (& docker exec $redis redis-cli INFO server | Select-String "redis_version").ToString().Trim()

    Start-Node $nodeA "node-a" $portA $PreviousImage
    Start-Node $nodeB "node-b" $portB $PreviousImage
    Wait-HttpOk "http://127.0.0.1:$portA/ready" $TimeoutSec | Out-Null
    Wait-HttpOk "http://127.0.0.1:$portB/ready" $TimeoutSec | Out-Null
    $baseA = "http://127.0.0.1:$portA"
    $baseB = "http://127.0.0.1:$portB"
    Assert-SchemaVersion 6
    Note "initial-v6-nodes" "two v6 nodes ready; schema version 6"

    $token = Login $baseA $ownerPassword
    $created = Invoke-Json -method "Post" -url "$baseA/api/pages" -token $token `
        -body @{ title = "V6 before rolling"; icon = "V"; parent = $null }
    if ($created.Status -ne 201) { Fail "v6 page create failed: $($created.Status) $($created.Body)" }
    $pageId = $created.Json.data.id
    $oldVideo = New-VideoBytes 524288 1
    $oldHash = Get-Sha256 $oldVideo
    $oldMediaId = Upload-Video $baseA $token $oldVideo
    Assert-Video $baseB $token $oldMediaId $oldVideo "v6 initial media"
    Note "initial-v6-data" "page and 512 KiB v6 media $oldMediaId ($oldHash) read from both v6 nodes"

    $seed = Invoke-Json -method "Post" -url "$baseB/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home" } -versioned
    if ($seed.Status -ne 200) { Fail "v6 CRDT seed failed: $($seed.Status) $($seed.Body)" }
    $homeResponse = Invoke-Json -method "Get" -url "$baseA/api/pages/p-home" -token $token
    $homeData = $homeResponse.Json.data
    $homeData.title = "V6 CRDT base"
    $basePatch = Invoke-Json -method "Patch" -url "$baseA/api/v2/pages/p-home" -token $token `
        -body $homeData -versioned
    if ($basePatch.Status -ne 200) { Fail "v6 CRDT page replacement failed: $($basePatch.Status) $($basePatch.Body)" }
    $syncOldA = Invoke-Json -method "Post" -url "$baseA/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    $syncOldB = Invoke-Json -method "Post" -url "$baseB/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    if ($syncOldA.Status -ne 200 -or $syncOldB.Status -ne 200) { Fail "v6 CRDT sync failed" }
    if ($syncOldA.Json.data.state_vector -ne $syncOldB.Json.data.state_vector) {
        Fail "v6 nodes have divergent CRDT state vectors"
    }
    Note "initial-v6-crdt" "v6 REST replacement and CRDT state vectors converged"

    # Stage 1: replace node B with the v7 image; migration applies while old A
    # continues serving.
    Replace-Node $nodeB "node-b" $portB $NextImage
    Wait-HttpOk "$baseB/ready" $TimeoutSec | Out-Null
    Assert-SchemaVersion 8
    $columnCount = [int](Get-DbScalar "SELECT COUNT(*) FROM information_schema.columns WHERE table_name='cluster_content_objects' AND column_name='size_bytes'")
    if ($columnCount -ne 1) { Fail "schema v7 size_bytes column missing" }
    $triggerCount = [int](Get-DbScalar "SELECT COUNT(*) FROM pg_trigger WHERE tgname='cluster_content_size_bytes' AND NOT tgisinternal")
    if ($triggerCount -ne 1) { Fail "schema v7 size trigger missing" }
    $legacyNull = Get-DbScalar "SELECT size_bytes IS NULL FROM cluster_content_objects WHERE upload_id='$oldMediaId'"
    if ($legacyNull -ne "t") { Fail "v6 content row was unexpectedly rewritten during migration" }
    Assert-Video $baseB $token $oldMediaId $oldVideo "v7 node reading legacy v6 media"
    Note "stage-b-v7-migration" "node B migrated schema v6 to v7 (size_bytes + trigger), legacy row NULL and readable"

    # Mixed-version writes: old v6 node A and new v7 node B share leases/events.
    Set-PageTitle $baseA $token $pageId "Written by v6 node during mixed"
    Assert-PageTitle $baseB $token $pageId "Written by v6 node during mixed"
    Note "mixed-version-old-write" "v6 node A write read on v7 node B"

    Set-PageTitle $baseB $token $pageId "Written by v7 node during mixed"
    Assert-PageTitle $baseA $token $pageId "Written by v7 node during mixed"
    Note "mixed-version-new-write" "v7 node B write read on v6 node A"

    $newVideo = New-VideoBytes 393216 2
    $newHash = Get-Sha256 $newVideo
    $newMediaId = Upload-Video $baseB $token $newVideo
    $syncOldWorkspace = Invoke-Json -method "Get" -url "$baseA/api/v2/workspace" -token $token -versioned
    if ($syncOldWorkspace.Status -ne 200) { Fail "v6 node workspace sync failed" }
    Assert-Video $baseA $token $newMediaId $newVideo "v6 node reading v7 media"
    $newSize = Get-DbScalar "SELECT size_bytes FROM cluster_content_objects WHERE upload_id='$newMediaId'"
    if ([int64]$newSize -ne $newVideo.Length) { Fail "v7 media row size_bytes mismatch: $newSize" }

    $oldAfterVideo = New-VideoBytes 196608 3
    $oldAfterHash = Get-Sha256 $oldAfterVideo
    $oldAfterMediaId = Upload-Video $baseA $token $oldAfterVideo
    $syncNewWorkspace = Invoke-Json -method "Get" -url "$baseB/api/v2/workspace" -token $token -versioned
    if ($syncNewWorkspace.Status -ne 200) { Fail "v7 node workspace sync failed" }
    Assert-Video $baseB $token $oldAfterMediaId $oldAfterVideo "v7 node reading media written by v6 node"
    $oldAfterSize = Get-DbScalar "SELECT size_bytes FROM cluster_content_objects WHERE upload_id='$oldAfterMediaId'"
    if ([int64]$oldAfterSize -ne $oldAfterVideo.Length) {
        Fail "trigger did not populate size_bytes for v6 media write: $oldAfterSize"
    }
    Note "mixed-version-content" "v6/v7 nodes read each other's 384 KiB / 192 KiB media; migrated size metadata exact ($newMediaId, $oldAfterMediaId)"

    $mixedHome = Invoke-Json -method "Get" -url "$baseB/api/pages/p-home" -token $token
    $mixedData = $mixedHome.Json.data
    $mixedData.title = "Mixed version CRDT"
    $mixedPatch = Invoke-Json -method "Patch" -url "$baseB/api/v2/pages/p-home" -token $token `
        -body $mixedData -versioned
    if ($mixedPatch.Status -ne 200) { Fail "v7 mixed-version CRDT replacement failed: $($mixedPatch.Status) $($mixedPatch.Body)" }
    $mixedA = Invoke-Json -method "Post" -url "$baseA/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    $mixedB = Invoke-Json -method "Post" -url "$baseB/api/v2/crdt/sync" -token $token `
        -body @{ page_id = "p-home"; state_vector = $null } -versioned
    if ($mixedA.Status -ne 200 -or $mixedB.Status -ne 200) { Fail "mixed-version CRDT sync failed" }
    if ($mixedA.Json.data.state_vector -ne $mixedB.Json.data.state_vector) {
        Fail "mixed-version CRDT state vectors diverged"
    }
    Note "mixed-version-crdt" "v7 REST replacement converged with v6 node's CRDT projection"

    # Stage 2: replace old node A with the v7 image.
    Replace-Node $nodeA "node-a" $portA $NextImage
    Wait-HttpOk "$baseA/ready" $TimeoutSec | Out-Null
    Assert-SchemaVersion 8
    Assert-PageTitle $baseA $token $pageId "Written by v7 node during mixed"
    Assert-PageTitle $baseB $token $pageId "Written by v7 node during mixed"
    Assert-Video $baseA $token $oldMediaId $oldVideo "upgraded A legacy media"
    Assert-Video $baseA $token $newMediaId $newVideo "upgraded A v7 media"
    Assert-Video $baseA $token $oldAfterMediaId $oldAfterVideo "upgraded A v6-after-migration media"
    Assert-Video $baseB $token $oldMediaId $oldVideo "final B legacy media"
    Assert-Video $baseB $token $newMediaId $newVideo "final B v7 media"
    Assert-Video $baseB $token $oldAfterMediaId $oldAfterVideo "final B v6-after-migration media"

    Set-PageTitle $baseA $token $pageId "After both nodes upgraded"
    Assert-PageTitle $baseB $token $pageId "After both nodes upgraded"
    Note "stage-a-v7-upgrade" "node A replaced with v7; both nodes read all media and final mixed edit"

    # Compatibility guard: the old v6 image must fail closed on a v7 schema.
    Start-Tracked $oldGuard @(
        "--network", $network,
        "-e", "ION_OF_NOTES_DEPLOYMENT_MODE=multi-node-self-hosted",
        "-e", "ION_OF_NOTES_NODE_ID=node-old-guard",
        "-e", "ION_OF_NOTES_DATABASE_BACKEND=postgres",
        "-e", "ION_OF_NOTES_MEDIA_BACKEND=shared",
        "-e", "ION_OF_NOTES_REALTIME_BACKEND=shared",
        "-e", "ION_OF_NOTES_WORKER_BACKEND=shared",
        "-e", "ION_OF_NOTES_POSTGRES_URL=postgres://postgres:${password}@${pg}:5432/${database}",
        "-e", "ION_OF_NOTES_REDIS_URL=redis://${redis}:6379",
        "-e", "ION_OF_NOTES_OWNER_PASSWORD=$ownerPassword",
        $PreviousImage, "--serve", "0.0.0.0:8787"
    )
    $deadline = (Get-Date).AddSeconds(20)
    $state = ""
    while ((Get-Date) -lt $deadline) {
        $state = (& docker inspect -f "{{.State.Status}}" $oldGuard 2>$null)
        if ($state -eq "exited") { break }
        Start-Sleep -Milliseconds 300
    }
    if ($state -ne "exited") { Fail "old v6 image did not exit against schema v7" }
    $oldGuardExit = [int](& docker inspect -f "{{.State.ExitCode}}" $oldGuard)
    $oldGuardLogs = (& docker logs $oldGuard 2>&1 | Out-String)
    if ($oldGuardExit -eq 0 -or $oldGuardLogs -notmatch "database schema version 8 is newer than supported version 6") {
        Fail "old v6 image compatibility guard failed: exit $oldGuardExit logs $oldGuardLogs"
    }
    Note "old-image-rejects-v7" "v6 image refused migrated schema: $($oldGuardLogs.Trim() -replace '\s+', ' ')"

    New-Item -ItemType Directory -Force -Path $summaryPath | Out-Null
    & docker logs $nodeA *> (Join-Path $summaryPath "next-a.log")
    & docker logs $nodeB *> (Join-Path $summaryPath "next-b.log")
    Set-Content -Encoding UTF8 (Join-Path $summaryPath "old-guard.log") $oldGuardLogs
    $summary = [ordered]@{
        status = "passed"
        recorded_at = (Get-Date).ToUniversalTime().ToString("o")
        previous_ref = $PreviousRef
        previous_revision = $previousRevision
        previous_image = $PreviousImage
        previous_image_id = $previousImageId
        next_image = $NextImage
        next_image_id = $nextImageId
        current_head_revision = $currentRevision
        working_tree_dirty = $workingTreeDirty
        postgres_version = $pgVersion
        redis_version = $redisVersion
        schema_before = 6
        schema_after = 8
        page_id = $pageId
        legacy_media_id = $oldMediaId
        legacy_media_sha256 = $oldHash
        v7_media_id = $newMediaId
        v7_media_sha256 = $newHash
        v6_after_migration_media_id = $oldAfterMediaId
        v6_after_migration_media_sha256 = $oldAfterHash
        scenarios = $scenarios
    }
    $summary | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 $summaryFile
    Write-Host "ROLLING MIGRATION SMOKE PASSED" -ForegroundColor Green
} finally {
    foreach ($name in $createdContainers) {
        & docker rm -f $name 2>$null | Out-Null
    }
    & docker network rm $network 2>$null | Out-Null
    if ($worktreeAdded) {
        & git worktree remove --force $worktree 2>$null | Out-Null
        if (Test-Path $worktree) { Remove-Item -Recurse -Force $worktree -ErrorAction SilentlyContinue }
    }
    if ($builtPrevious) { & docker image rm $PreviousImage 2>$null | Out-Null }
    if ($builtNext) { & docker image rm $NextImage 2>$null | Out-Null }
    Pop-Location
}
