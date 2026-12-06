#!/usr/bin/env bash
# Post Vanta notifications to Discord.
#
#   ./scripts/discord.sh release <release.json>
#   ./scripts/discord.sh issue <opened|LABEL> <issue.json>
#   ./scripts/discord.sh post <channel>
#
# Webhook URLs come from DISCORD_WEBHOOK_<CHANNEL> environment variables,
# where the channel name is upper-cased with dashes replaced by underscores
# (for example bug-reports -> DISCORD_WEBHOOK_BUG_REPORTS).
#
# Set DISCORD_DRY_RUN=1 to print the payloads instead of sending them.

set -euo pipefail

FOOTER='Vanta Launcher • getvanta.xyz'
AVATAR='https://getvanta.xyz/assets/apple-touch-icon.png'
COLOR=15922165 # #F2F3F5, the light accent bar in the existing posts.

usage() {
    sed -n '2,6p' "$0" | sed 's/^# \{0,1\}//' >&2
    exit 2
}

# Replace the webhook URL of a channel with a placeholder before logging.
hook_var() {
    local channel=${1//-/_}
    printf 'DISCORD_WEBHOOK_%s' "${channel^^}"
}

hook_url() {
    local var url
    var=$(hook_var "$1")
    url=${!var:-}
    if [[ -z $url ]]; then
        echo "discord: $var is not set" >&2
        return 1
    fi
    printf '%s' "$url"
}

truncate() {
    local text=$1 limit=$2
    if (( ${#text} > limit )); then
        printf '%s…' "${text:0:limit-1}"
    else
        printf '%s' "$text"
    fi
}

payload() {
    local title=$1 description=$2 image=${3:-}
    jq -n \
        --arg title "$title" \
        --arg description "$description" \
        --arg footer "$FOOTER" \
        --arg avatar "$AVATAR" \
        --arg image "$image" \
        --argjson color "$COLOR" \
        '{
            username: "Vanta Launcher",
            avatar_url: $avatar,
            allowed_mentions: { parse: [] },
            embeds: [{
                title: $title,
                description: $description,
                color: $color,
                footer: { text: $footer }
            } + (if $image == "" then {} else { image: { url: $image } } end)]
        }'
}

send() {
    local channel=$1 body=$2 code attempt
    if [[ ${DISCORD_DRY_RUN:-0} == 1 ]]; then
        printf -- '--- %s ---\n%s\n' "$channel" "$body"
        return 0
    fi
    local url
    url=$(hook_url "$channel")
    for attempt in 1 2 3; do
        code=$(printf '%s' "$body" | curl -sS --max-time 20 \
            -H 'Content-Type: application/json' --data-binary @- \
            -o /tmp/vanta-discord-body -w '%{http_code}' "$url")
        case $code in
            2??) return 0 ;;
            429)
                # Respect Discord's rate limit hint when it gives one.
                sleep "$(jq -r '.retry_after // 2' /tmp/vanta-discord-body 2>/dev/null || echo 2)"
                ;;
            *) ;;
        esac
        if (( attempt == 3 )); then
            echo "discord: $channel returned HTTP $code" >&2
            cat /tmp/vanta-discord-body >&2 || true
            return 1
        fi
        sleep 1
    done
}

# Asset URL from a release JSON document, matching the asset name regex.
asset_url() {
    local json=$1 regex=$2
    jq -r --arg re "$regex" \
        '[.assets[] | select(.name | test($re)) | .browser_download_url][0] // empty' \
        "$json"
}

release() {
    local json=$1 tag version url body description
    tag=$(jq -r '.tag_name' "$json")
    version=${tag#v}
    url=$(jq -r '.html_url' "$json")
    body=$(jq -r '.body // ""' "$json")

    description=$(printf '%s\n' "$body" \
        | sed -E '/^## /d' \
        | sed -E 's/^### (.*)$/**\1**/' \
        | sed -E '/./,$!d')
    description=$(truncate "$description" 3900)
    description+=$'\n\n'"**[Full release notes]($url)**"

    send changelog "$(payload "✦ RELEASE NOTES — $version" "$description")"

    local setup portable linux appimage deb arch
    setup=$(asset_url "$json" '^Vanta-Setup-.*\.exe$')
    portable=$(asset_url "$json" '-portable\.exe$')
    linux=$(asset_url "$json" '^vanta-.*-x86_64-linux\.tar\.gz$')
    appimage=$(asset_url "$json" '\.AppImage$')
    deb=$(asset_url "$json" '\.deb$')
    arch=$(asset_url "$json" '\.pkg\.tar\.zst$')

    local downloads="**Version $version** is out. Grab it for your platform."
    if [[ -n $setup || -n $portable ]]; then
        downloads+=$'\n\n'"**Windows**"
        [[ -n $setup ]] && downloads+=" · [Installer]($setup)"
        [[ -n $portable ]] && downloads+=" · [Portable]($portable)"
    fi
    if [[ -n $linux || -n $appimage || -n $deb || -n $arch ]]; then
        downloads+=$'\n\n'"**Linux**"
        [[ -n $linux ]] && downloads+=" · [Tarball]($linux)"
        [[ -n $appimage ]] && downloads+=" · [AppImage]($appimage)"
        [[ -n $deb ]] && downloads+=" · [.deb]($deb)"
        [[ -n $arch ]] && downloads+=" · [Arch]($arch)"
    fi
    downloads+=$'\n\n'"For help, visit **#get-help** · [getvanta.xyz](https://getvanta.xyz/)"
    send download "$(payload "✦ DOWNLOAD VANTA $version" "$downloads")"

    # Announcements are for milestones, not every patch.
    if [[ $version =~ ^[0-9]+\.[0-9]+\.0$ ]]; then
        local announcement="**Vanta $version is out.**"$'\n\n'
        announcement+="The full notes are in **#changelog**, and downloads are in **#download**."$'\n\n'
        announcement+="[Release notes]($url) · [getvanta.xyz](https://getvanta.xyz/)"
        send announcements "$(payload "✦ VANTA $version" "$announcement")"
    fi
}

issue_channel() {
    local label=${1,,}
    case $label in
        bug) echo bug-reports ;;
        enhancement | feature | suggestion | suggestions) echo suggestions ;;
        known-issue | 'known issue') echo known-issues ;;
        *) return 1 ;;
    esac
}

issue_title() {
    case $1 in
        bug-reports) echo '✦ NEW BUG REPORT' ;;
        suggestions) echo '✦ NEW SUGGESTION' ;;
        known-issues) echo '✦ KNOWN ISSUE' ;;
    esac
}

issue() {
    local mode=$1 json=$2 channel='' label number title url login body description
    number=$(jq -r '.number' "$json")
    title=$(jq -r '.title' "$json")
    url=$(jq -r '.html_url' "$json")
    login=$(jq -r '.user.login' "$json")
    body=$(jq -r '.body // ""' "$json")

    if [[ $mode == opened ]]; then
        # Prefer the strongest label when an issue arrives already labelled.
        local labels
        labels=$(jq -r '[.labels[].name | ascii_downcase] | join("\n")' "$json")
        for label in known-issue bug enhancement feature suggestion; do
            if grep -qxF "$label" <<<"$labels"; then
                channel=$(issue_channel "$label") || true
                if [[ -n $channel ]]; then
                    break
                fi
            fi
        done
    else
        channel=$(issue_channel "$mode") || true
    fi
    if [[ -z $channel ]]; then
        # Most issues are opened without labels; they stay off Discord until
        # someone adds one.
        if [[ $mode == opened ]]; then
            return 0
        fi
        echo "discord: no channel for issue label '$mode'" >&2
        return 0
    fi

    description="**$title**"$'\n\n'
    body=$(truncate "$body" 1200)
    [[ -n $body ]] && description+="$body"$'\n\n'
    description+="[Issue #$number]($url) · opened by **$login**"

    send "$channel" "$(payload "$(issue_title "$channel")" "$description")"
}

post() {
    local channel=$1 title=${DISCORD_TITLE:-} message=${DISCORD_MESSAGE:-} link=${DISCORD_URL:-} image=${DISCORD_IMAGE:-}
    if [[ -z $title || -z $message ]]; then
        echo 'discord: DISCORD_TITLE and DISCORD_MESSAGE are required' >&2
        return 2
    fi
    if [[ -n $link ]]; then
        message+=$'\n\n'"$link"
    fi
    send "$channel" "$(payload "$title" "$(truncate "$message" 4000)" "$image")"
}

case ${1:-} in
    release) [[ $# -eq 2 ]] || usage; release "$2" ;;
    issue) [[ $# -eq 3 ]] || usage; issue "$2" "$3" ;;
    post) [[ $# -eq 2 ]] || usage; post "$2" ;;
    *) usage ;;
esac
