param(
    [Parameter(Mandatory = $true)][string]$RepoName,
    [string]$Owner = "",
    [ValidateSet("private", "public")][string]$Visibility = "private"
)

$ErrorActionPreference = "Stop"
$gh = "gh"
if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    $candidate = "C:\Program Files\GitHub CLI\gh.exe"
    if (Test-Path $candidate) { $gh = $candidate } else { throw "GitHub CLI (gh) not found. Open a new terminal first (PATH refresh)." }
}

& $gh auth status 2>&1 | Out-Null
if ($LASTEXITCODE -ne 0) {
    Write-Host "Not logged into GitHub CLI. Running interactive login..."
    & $gh auth login -h github.com -p https -w
}

$target = if ($Owner) { "$Owner/$RepoName" } else { $RepoName }

# Ensure main branch & clean state is committed (caller should commit first or we commit here)
git rev-parse --is-inside-work-tree | Out-Null
git add -A
$dirty = git status --porcelain
if ($dirty) {
    git commit -m "chore: Tauri + Go + Rust Discord 2017 client, iOS sideload workflow"
}

$existing = git remote get-url origin 2>$null
if (-not $existing) {
    if ($Visibility -eq "private") {
        & $gh repo create $target --private --source . --remote origin --push
    } else {
        & $gh repo create $target --public --source . --remote origin --push
    }
} else {
    git push -u origin HEAD
}

# Ensure default branch is main
git branch -M main
git push -u origin main

# Trigger iOS build workflow manually (also runs automatically on push to main)
& $gh workflow run ios-unsigned-ipa.yml
Write-Host ""
Write-Host "Pushed and triggered 'Build iOS Unsigned IPA (Sideload)'."
Write-Host "Watch runs:  gh run list --workflow=ios-unsigned-ipa.yml"
Write-Host "Download IPA once green (gh run watch):"
Write-Host "  gh run download --name Discord2017-iOS-unsigned-ipa"
