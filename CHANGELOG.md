# Changelog

All notable changes to Vanta are documented here. The format follows [Conventional Commits](https://www.conventionalcommits.org/).

## Unreleased

### New features

- **World backups**: a new Worlds tab on every instance backs up a world with one click, restores it later and deletes old backups; the current world is saved before a restore, so you can undo it
- Deleting an instance backs up its worlds first, unless you untick it; if a world cannot be backed up, nothing is deleted
- Backups are normal zip files kept outside the instance, so they are still there after you delete it

### Fixes

- Checkboxes now react to mouse clicks: the Snapshots and Old versions filters and the export options only worked with the keyboard

## 0.1.13 (2026-12-23)

Microsoft sign-in is here. Sign in with the account that owns Minecraft: Java Edition to play with online servers, your own skin and Realms. This release also brings Vanta in line with Mojang's rules for third-party launchers.

### Accounts

- **Microsoft sign-in** is enabled in official builds: enter the code Vanta shows on microsoft.com/link, switch between several accounts and stay signed in; tokens are kept only in your system keychain
- Offline players unlock once an account that owns Minecraft: Java Edition is signed in, as Mojang's usage guidelines require for launchers that use Microsoft sign-in
- Offline players from earlier versions are kept and work again as soon as you sign in
- Pressing Play on a locked offline player opens Accounts and explains what to do instead of failing
- Clearer sign-in errors, including a dedicated message if Minecraft rejects the app registration

### Fixes

- Stopping a game from Vanta on Windows no longer shows a "Minecraft closed unexpectedly" message (#12)

### Security

- Updated the library that reads JSON from Mojang, Modrinth and the Vanta API: specially crafted data could crash the launcher or slip past validation
- Updated URL handling, where a crafted address could crash the launcher
- Updated the Markdown parser that comes with the interface toolkit, which could stall on crafted text
- Replaced library versions their authors have withdrawn

## 0.1.12 (2026-12-06)

### New features

- **Cosmetics**: a new Cosmetics tab picks up your Minecraft account skin, previews it live in Classic or Slim and can upload a custom 64×64 skin, validated and synced to Fabric instances
- **Vanta Client mod**: an optional Fabric client mod adds the branded tab header, player badges, ping on the tab list and skins shared by other Vanta players; it installs automatically before launching a compatible instance
- **Cosmetics API**: a small FastAPI + SQLite service stores profiles and skins, tracks presence and serves client mod builds, with PNG validation and rate limiting
- Local mods now show their own icon, read from the mod jar's `fabric.mod.json` or `quilt.mod.json`
- Settings gains a Cosmetics section with a toggle for installing the client mod

### Fixes

- Badge labels are centred on both axes
- Sidebar navigation items are wider and easier to hit, with the Cosmetics tab alongside the others

## 0.1.11 (2026-10-28)

### New features

- New opening animation: the pixel V is drawn block by block like a pen stroke, while the name and the block bar load in step with it
- Compact Library cards: the name and details sit beside the icon, so more instances fit on screen

### Fixes

- The console header fits narrow windows; its buttons are no longer cut off
- The home screen fits the smallest window size, and the Recent cards line up with the card above them

## 0.1.10 (2026-10-28)

### Fixes

- After resizing or moving the window, the resize cursor no longer sticks and clicks no longer start another resize
- Double-clicking the title bar maximizes the window again
- The About section in Settings keeps its links on their own row and shows the app version

## 0.1.9 (2026-10-28)

### New features

- The pixel Vanta logo is now the app icon everywhere: the window and taskbar, the Windows .exe and installer, Linux menus and the AppImage

## 0.1.8 (2026-10-28)

### Fixes

- Block icons have rounded corners with software rendering too, instead of a square block over a rounded tile
- The glow on the home screen stays centred behind the instance icon in smaller windows

## 0.1.7 (2026-10-28)

### New features

- Mod, pack and shader icons are rounded squares in Browse, the project page and an instance's content list (also with software rendering)

## 0.1.6 (2026-10-28)

### New features

- A new pixel look built around the block icons: Pixelify Sans for titles, labels and buttons, pixel icons, block-style buttons with hard shadows, square controls and a faint pixel grain
- Pixel loading screen: the V builds up in steps, the name types in and a block bar fills
- Pixel version of the Vanta logo and a stepped pixel spinner

## 0.1.5 (2026-10-28)

### New features

- Opening animation: the Vanta mark rises in with an accent glow and the name appears letter by letter (click to skip; off with "Reduce motion")
- New Linux download `Vanta-linux-x86_64.tar.gz`: extract it and double-click `vanta`, no extra steps

### Fixes

- The new-instance icon tooltip no longer covers the mod loader label

## 0.1.4 (2026-10-28)

### New features

- A single Play control: it fills with live download progress, then shows "Playing" with the play time and a Stop button
- 22 original pixel-art block icons for instances, plus the Vanta mark in your accent color (the new default)
- The AppImage shows the Vanta icon in file managers

### Fixes

- "Starting game" no longer stays on screen while the game is running
- Shorter progress labels that fit the Play control
- Release signing works with the passwordless signing key

## 0.1.3 (2026-10-28)

### New features

- Play with an offline account: just pick a username. The same name always keeps the same player, so inventories and progress persist, also on friends' LAN worlds
- Microsoft sign-in is shown as coming soon in official builds
- New instances get an icon in your accent color with the first letter of their name
- Smaller default window (800×520)

### Fixes

- Text in dialogs, the console and notifications is sharp
- Notifications hide after four seconds and their text is centered
- The icon picker no longer overflows the new-instance dialog
- Windows installer builds again in the release workflow

## 0.1.2 (2026-10-28)

### New features

- Rounded window corners and rounded window controls
- Clicking a Browse result opens its details inside Vanta; Install always works and asks which instance to use, or offers to create one
- Compact new-instance dialog with a working mod loader picker; Enter creates the instance
- Play starts Microsoft sign-in when you are not signed in yet
- Slim, draggable scrollbars; memory shown in GB; the first Java download is labelled
- Smaller default window and a crisp vector logo

### Fixes

- Dragging a slider no longer scrolls the page
- The loading spinner is smooth and sits inside its button
- Dialogs scroll when the window is too small, so their buttons stay reachable

## 0.1.1 (2026-10-28)

### New features

- New Vanta icon for the program, the in-app logo and the website favicon
- Azure is now the default accent color

## 0.1.0 (2026-10-28)

### New features

- **core:** Versions, downloads, Java, auth, loaders and launching
- **modrinth:** Typed Modrinth API client with dependency resolution
- **ui:** Design tokens, component library, logo, icons and Inter font
- **ui:** Shell, pages and dialogs with animated transitions
- **app:** Connect the UI to core: accounts, instances, launching, browse, settings, updater
- **web:** Landing page with OS-aware downloads and GitHub Pages deploy

### Performance

- Use the ring crypto provider and subset the bundled fonts
- Smaller release binary, software rendering option, measured numbers

### Documentation

- README, architecture, design system, releasing and community files

### Build and release

- Set up cargo workspace, CI and dependency policy
- Release workflow and packages for Windows and Linux
- Keep editor-local folders out of the shared ignore file
- **deps:** Update Slint to 1.18 and zip to 9, fix advisories
