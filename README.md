# Quiet Radar

Side job icons (green, with a $) and banks stick to the edge of the radar wherever you are. With this PengVIn mod they show up only when you are close (about 150 m). They stay on the big map. Story missions and your waypoint are left alone.

> **This mod is designed to work on a NON-OFFICIAL port of GTA VI on PC.**
> It may be unstable or not work properly.
>
> This mod contains:
>
> - No files belonging to Rockstar Games
> - No port or files required for a port
> - No bypassing of anti-piracy protections

## Settings

Under **Mods > Quiet Radar**:

- **Side jobs only when close** (on)
- **Banks only when close** (on)
- **Missions only when close** (off): mission icons too, main missions included
- **No dot in the world for new missions** (on): a mission invitation also shows a pink dot in the world, however far away it is. This takes the dot away; the icon on the map stays
- **Write the icon list to the log** (off): only needed to find out about another icon

## How it works

Once a second the mod looks through the list of map icons and puts the game's own "short range" rule on the ones above. Turning a switch off takes the rule away again. For the pink dot it leaves the last part out of the look the game gives to mission invitations, and puts it back when switched off. No code is patched and nothing is written to your save. It only runs on game version 1.0.2.1.

Icons are picked by their style, so an icon another mod adds with the same style is treated the same way.

## Build

    cargo build --release --locked

You need Rust. Copy `mod.toml` and `target/release/libquiet_radar.so` into a folder `quiet-radar` in PengVIn's `mods` folder, then switch the mod on in the launcher.

## Licence

GPL-3.0-or-later, see [LICENSE](LICENSE). `crates/pengvin-mod` is PengVIn's mod SDK, GPL-3.0-or-later. Not affiliated with or endorsed by Rockstar Games or Take-Two Interactive.
