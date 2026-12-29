# Error codes

| Code | Meaning / Cause |
| --- | --- |
| `MAKO-CFG-0001` | The configuration path lacks a parent directory. |
| `MAKO-CFG-0002` | The configuration directory could not be created. |
| `MAKO-CFG-0003` | The temporary configuration file could not be written. |
| `MAKO-CFG-0004` | The configuration file could not be replaced. |
| `MAKO-CFG-0005` | An existing preferences file could not be read. |
| `MAKO-CFG-0006` | The instance activation socket could not be created or contacted. |
| `MAKO-CFG-0007` | The preferences file is not valid TOML. It was left unchanged. |
| `MAKO-CFG-0008` | An existing preference has an invalid value or type. The original file was kept. |
| `MAKO-CLI-0001` | The requested startup option is unknown. |
| `MAKO-CLI-0002` | More than one startup option was supplied. |
| `MAKO-IMPORT-0001` | The selected ZIP could not be opened or read. |
| `MAKO-IMPORT-0002` | The selected ZIP exceeds the archive size limit. |
| `MAKO-IMPORT-0003` | The custom ZIP could not be installed. |
| `MAKO-IMPORT-0004` | The requested pack cannot be uninstalled as a custom chibi. |
| `MAKO-IMPORT-0005` | The installed ZIP could not be removed. |
| `MAKO-PACK-0001` | A chibi archive could not be opened or read. |
| `MAKO-PACK-0002` | The archive lacks a valid chibi name. |
| `MAKO-PACK-0003` | The PNG data could not be read or decoded. |
| `MAKO-PACK-0004` | The skeleton definition contains invalid data. |
| `MAKO-PACK-0005` | The animation definition contains invalid data. |
| `MAKO-PACK-0006` | The aggregate chibi archive size limit was exceeded. |
| `MAKO-PACK-0007` | An individual entry in the chibi archive exceeds its size limit. |
| `MAKO-PACK-0008` | A chibi archive text entry is not valid UTF-8. |
| `MAKO-PACK-0009` | A PNG requires too large a decode buffer. |
| `MAKO-PACK-0010` | A chibi PNG does not use 8-bit RGBA pixels. |
| `MAKO-PACK-0011` | An image for a chibi PNG could not be allocated. |
| `MAKO-PACK-0012` | No visible image matches any body part or animation. |
| `MAKO-SESS-0001` | A native Wayland session has no Wayland display socket. |
| `MAKO-SESS-0002` | No supported desktop session was detected. |
| `MAKO-UI-0002` | The tray panel could not be opened. |
| `MAKO-UI-0003` | KWin work area and fullscreen tracking could not start. |
| `MAKO-UI-0004` | The tray icon could not be registered. |
| `MAKO-UI-0005` | A link could not be opened. |
| `MAKO-UI-0006` | The graceful shutdown signal handler could not be registered. |
| `MAKO-UI-0008` | The iced event loop failed. |
| `MAKO-UI-0009` | The scene thread stopped unexpectedly. |
| `MAKO-UI-0010` | KDE autostart could not be created, updated or removed. |
| `MAKO-UI-0011` | The runtime for desktop portal events could not start. |
| `MAKO-UI-0012` | An existing KDE autostart entry belongs to a different installation. |
| `MAKO-UPDATE-0001` | The request for the latest GitHub release failed. |
| `MAKO-UPDATE-0002` | Could not read the GitHub release response. |
| `MAKO-UPDATE-0003` | GitHub returned an invalid release response. |
| `MAKO-UPDATE-0004` | GitHub did not return valid stable release metadata. |
| `MAKO-WEATHER-0001` | The Open-Meteo city request failed. |
| `MAKO-WEATHER-0002` | The Open-Meteo precipitation request failed. |
| `MAKO-WEATHER-0003` | Could not read the Open-Meteo city response. |
| `MAKO-WEATHER-0004` | Open-Meteo returned invalid city data. |
| `MAKO-WEATHER-0005` | Could not read the Open-Meteo precipitation response. |
| `MAKO-WEATHER-0006` | Open-Meteo returned invalid precipitation data. |
| `MAKO-WL-0001` | The Wayland display could not be connected. |
| `MAKO-WL-0002` | The compositor does not provide the native Wayland layer shell. |
| `MAKO-WL-0003` | The Wayland pointer input region could not be created. |
| `MAKO-WL-0004` | Wayland event dispatch failed. |
| `MAKO-WL-0005` | Wayland globals could not be read. |
| `MAKO-WL-0006` | The Wayland compositor global is unavailable. |
| `MAKO-WL-0007` | The Wayland shared-memory global is unavailable. |
| `MAKO-WL-0008` | The Wayland shared buffer pool could not be created. |
| `MAKO-WL-0009` | The Wayland frame buffer could not be mapped for drawing. |
| `MAKO-WL-0010` | A frame buffer could not be attached to the Wayland surface. |
| `MAKO-WL-0011` | A Wayland frame allocation failed. |
| `MAKO-WORLD-0001` | The saved scene could not be read. |
| `MAKO-WORLD-0002` | The scene could not be saved. |
| `MAKO-WORLD-0003` | The scene save lock could not be acquired. |
| `MAKO-WORLD-0004` | The damaged scene could not be backed up. |
| `MAKO-WORLD-0005` | The scene contained invalid objects or attachments. A backup was saved before repair. |
| `MAKO-X11-0001` | An X11 protocol request failed. |
| `MAKO-X11-0002` | The X11 screen has no suitable 32-bit color visual. |
| `MAKO-X11-0003` | The X11 input region could not be updated. |
| `MAKO-X11-0004` | The X11 display could not be connected. |

## Deprecated codes

| Code | Meaning / Cause |
| --- | --- |
| `MAKO-CI-0002` | The package failed to map a native window in the smoke session. |
| `MAKO-CI-0003` | The AppImage channel is unknown. |
| `MAKO-CI-0005` | The zsync header is malformed or contains duplicate fields. |
| `MAKO-CI-0006` | The zsync file does not describe the published AppImage. |
| `MAKO-CI-0009` | The Trivy report names a different source commit. |
| `MAKO-CI-0010` | The Trivy report lacks a valid Cargo package inventory. |
| `MAKO-CI-0011` | The release scan found fixable, unwaived high or critical findings. |
| `MAKO-CI-0012` | A proposed dependency fix leaves its expected advisories open. |
| `MAKO-CI-0013` | The package version field could not be identified unambiguously. |
| `MAKO-CI-0014` | A fresh, passing release scan for the dev parent is missing. |
| `MAKO-CI-0015` | The initial feature release version does not end in zero. |
| `MAKO-CI-0016` | The stored weekly reservation does not match its source. |
| `MAKO-CI-0017` | No published stable version provides a patch release baseline. |
| `MAKO-CI-0018` | Synchronizing main into dev would cause a merge conflict. |
| `MAKO-CI-0019` | An updater pull request changes files outside its scope. |
| `MAKO-CI-0020` | The updater pull request head is not a valid Git SHA. |
| `MAKO-CI-0021` | GitHub did not provide a current conflict-free merge candidate. |
| `MAKO-CI-0022` | The security proposal is missing its verified advisory records. |
| `MAKO-CI-0023` | An updater proposal has an unknown type or invalid source. |
| `MAKO-CI-0024` | The proposed patch changes files outside the updater's scope. |
| `MAKO-CI-0025` | The proposed security patch has no verified fix records. |
| `MAKO-CI-0026` | The updater could not identify its newly created pull request. |
| `MAKO-CI-0027` | An upstream release asset is missing or ambiguous. |
| `MAKO-CI-0028` | An upstream release asset lacks a verified digest. |
| `MAKO-CI-0029` | A tool pin is missing or ambiguous in its source file. |
| `MAKO-CI-0031` | The stable Rust manifest has no recognizable version. |
| `MAKO-CI-0032` | The lockfile from an open dependency pull request could not be verified. |
| `MAKO-CI-0033` | The Linux inventory used to evaluate vulnerabilities is empty. |
| `MAKO-CI-0034` | A required X11 packaging library is unavailable. |
| `MAKO-CI-0035` | Git failed to start synchronizing main into dev. |
| `MAKO-CI-0037` | The native waiver scan does not match the inventory or findings of the full scan. |
| `MAKO-CI-0038` | Trivy suppressed a finding without a matching documented waiver. |
| `MAKO-CI-0039` | GitHub's activity history does not prove the main tip at the cutoff. |
| `MAKO-CI-0040` | The release source is absent from the current main history. |
| `MAKO-CI-0041` | A release tag already points to a different commit. |
| `MAKO-CI-0042` | The AppImage build architecture is unsupported. |
| `MAKO-CI-0043` | A host-coupled library was included in the final AppImage. |
| `MAKO-CI-0044` | The AppImage lacks the required stable GitHub update metadata. |
| `MAKO-CI-0045` | The smoke test received an unrecognized image family. |
| `MAKO-CI-0046` | GitHub did not return a readable dependency file. |
| `MAKO-CI-0047` | No supported Ubuntu LTS runner appears in the upstream catalog. |
| `MAKO-CI-0048` | The Ubuntu LTS smoke image matching the runner is unavailable. |
| `MAKO-CI-0049` | No stable Fedora smoke image appears in the upstream catalog. |
| `MAKO-CI-0050` | The appimagetool release tag has an unexpected format. |
| `MAKO-CI-0051` | A release build commit has a different parent from the verified source. |
| `MAKO-CI-0052` | The token for weekly Git tags is unavailable. |
| `MAKO-CI-0053` | A newer stable version was already published. |
| `MAKO-CI-0054` | A Trivy waiver lacks a valid advisory, exact scope, reason, or expiry within 30 days. |
| `MAKO-CI-0055` | The synchronized dev branch could not be pushed after a retry. |
| `MAKO-CI-0056` | The CI signing secret is missing or does not match the published Flatpak key. |
| `MAKO-CI-0057` | The existing GitHub Pages Flatpak repository could not be recovered. |
| `MAKO-CI-0058` | The deployed Flatpak commit or installer on GitHub Pages failed verification. |
| `MAKO-CI-0059` | Flathub did not advertise a stable Freedesktop runtime for x86_64. |
| `MAKO-CI-0060` | The signed Flatpak installer did not install from the expected remote. |
| `MAKO-CI-0061` | The Flatpak update did not advance the installed commit on its existing remote. |
| `MAKO-CI-0062` | The Flatpak update did not preserve the preferences or saved scene. |
| `MAKO-CI-0063` | The Flatpak tray did not register with the watcher in both native sessions. |
| `MAKO-CI-0064` | The standalone Flatpak did not install the expected signed commit. |
| `MAKO-CI-0065` | The settings window did not use the test KDE background color. |
| `MAKO-CI-0066` | The zsync checksum table length is inconsistent with the AppImage. |
| `MAKO-CI-0067` | The zsync file does not match the regenerated checksums. |
| `MAKO-CI-0068` | The upgrade check found an existing user installation or profile. |
| `MAKO-CI-0069` | The previous stable Flatpak digest did not match the release asset. |
| `MAKO-UI-0001` | The Slint window backend could not be selected. |
| `MAKO-UI-0007` | The settings window could not be opened. |
| `MAKO-CI-0001` | Deprecated. The unavailable Flatpak test build was requested. |
| `MAKO-CI-0004` | Deprecated. The AppImage included Fontconfig. |
| `MAKO-CI-0007` | Deprecated. No release could serve the separate prerelease channel. |
| `MAKO-CI-0008` | Deprecated. The prerelease channel AppImage failed its digest check. |
| `MAKO-CI-0030` | Deprecated. Reserved from earlier updater revisions. |
| `MAKO-CI-0036` | Deprecated. The former custom Trivy waiver parser rejected the file. |
