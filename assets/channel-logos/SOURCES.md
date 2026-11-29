# Launcher channel logos

Sources for the channel-logo sheet `@graphic channel_logos` in
`~/goya-tv/launcher.gscene`. Each brand SVG is converted with
`arachnid import-svg` (canvas 320,180, inset 0.14, ink #f4f1ea, no
background) and merged into one sheet by `~/goya-tv/tools/channel_logos.py`;
that tool also generates the four channel-card draw lines and `--check`s the
scene against its output. `scripts/check-arachnid.sh` re-runs the check.

Channels with no licence-clean brand mark (ITV, "5", E4, Film4, More4,
U&Dave, S4C, ITV4) are drawn in the scene as house seven-segment number
tiles, like the Goya Pairs tile; they show the channel's LCN, never a
fabricated brand. Channels not covered keep the plain picture cell.

| File | Source | Licence of the drawing |
| --- | --- | --- |
| bbc.svg | simple-icons 9.0.0 `icons/bbc.svg` (BBC blocks) | CC0-1.0 |
| channel4.svg | simple-icons 16.38.1 `icons/channel4.svg` | CC0-1.0 |
| sky.svg | simple-icons 16.38.1 `icons/sky.svg` | CC0-1.0 |
| quest.svg | simple-icons 16.38.1 `icons/quest.svg` | CC0-1.0 |

All files were fetched from jsDelivr's npm mirror on 2026-11-27. BBC, ITV,
Channel 4, Sky and Quest are trademarks of their owners; the marks identify
the channel a card tunes, on the owner's own TV, and imply no endorsement.
The BBC mark was later removed from simple-icons releases at the brand
owner's request and is absent from current versions.

## freeview_mark (TV Guide button)

No licence-clean Freeview brand SVG could be found (simple-icons 16.38.1 and
gilbarbara/logos both lack an entry; Wikimedia Commons hosts no free version
either). The `freeview_mark` @graphic in launcher.gscene is therefore a
house-drawn generic free-to-air broadcast mark (centre dot + two signal arcs),
not a reproduction of the Freeview wordmark. Drawn natively in GY-GVI/0, no
external source.
