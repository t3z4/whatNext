# Synthetic data generator (`tools/perf/synthgen.py`)

Seeded, deterministic generator of fake chat archives for stress
tests (RIF-81, WAVE-0.7.0 Pillar 4). Same seed means same dataset
on any machine, so measurements taken from two runs with the same
seed are comparable.

## Usage

```bash
python3 tools/perf/synthgen.py --tier 10k --seed 7 --out /tmp/synth-10k
python3 tools/perf/synthgen.py --tier 100k --seed 7 --out /tmp/synth-100k
python3 tools/perf/synthgen.py --tier 1m --seed 7 --out /tmp/synth-1m
python3 tools/perf/synthgen.py --tier 10k --seed 7 --out /tmp/synth-10k --verify
```

Run it on a worker box, never on the maintainer VM: the 1m tier
writes a large dataset and the load that follows it is a box job
(see `tools/perf/run_stress.sh` for the one-command driver).

## Tiers

| Tier | Messages | Chats (default) | Heaviest chat |
| --- | --- | --- | --- |
| `10k` | 10,000 | 500 | 1,000 |
| `100k` | 100,000 | 2,000 | 10,000 |
| `1m` | 1,000,000 | 10,000 | 100,000 |

`--chats N` overrides the chat count. `--members N` sizes the
huge group (default 2000 members). The heaviest chat always
carries 10 percent of the tier's messages.

## Output files

- `chats.jsonl`: one chat per line. Fields: `jid`, `title`,
  `kind` (`dm`, `group`, `channel`, `broadcast`), `member_count`,
  `preview`, `timestamp`, `unread`, `archived`, `pinned`,
  `muted`. Groups also carry `members` (full list only for the
  huge group; a sampled list otherwise).
- `messages.jsonl`: one message per line. Fields: `id`,
  `chat_jid`, `sender` (null means "me"), `sender_jid`, `body`,
  `timestamp`, `from_me`, `kind` (`text`, `photo`, `video`,
  `voice`, `document`, `sticker`, `poll`, `event`, `location`,
  `contact`), `caption`, `seconds`, `size_bytes`,
  `quoted_sender`, `quoted_body`, `reactions`, `edited`,
  `forwarded`, `forwarding_score`, `starred`, `media_ref`,
  `poll`, `event`, `location`. Kind-specific details live in the
  matching field and are null otherwise.
- `manifest.json`: `schema_version`, `seed`, `tier`, counts,
  `heaviest_chat_jid` and its message count, `huge_group_jid`
  and its member count, probe search terms with planted hit
  counts, `build_seconds`, and per-file byte size plus SHA-256.

## Determinism

The generator draws every random choice from one
`random.Random(seed)` and uses a fixed base timestamp, so
re-running with the same seed and the same tier, chat count and
member count reproduces byte-identical `chats.jsonl` and
`messages.jsonl` (check with `--verify`, which re-reads the files
and compares counts and hashes against the manifest). The manifest
itself carries `build_seconds`, which varies by machine and is
not part of the determinism claim.

## What the data looks like

Chat mix: roughly 65 percent DMs, 25 percent groups, 5 percent
channels, 5 percent broadcasts. Message mix per hundred: 62 text,
10 photo, 5 video, 4 voice, 4 document, 4 sticker, 3 poll,
2 event, 2 location, 1 contact, and the remainder text. About
3 percent of messages quote the previous message in the same
chat; about 15 percent carry a reaction; 3 percent are edited,
5 percent forwarded, 2 percent starred.

Probe terms for the search scenario (S3): the common term
`meridian-briefing` is planted in about 2 percent of text bodies, and the
rare term `zephyr-quay-7` in exactly three messages, all inside
the heaviest chat. The manifest records both planted counts, so
the loader can cross-check the search results against them. The
common term is a planted token on purpose: ordinary words from
the body fragments (like "meeting") also occur unplanted, which
would make the expected hit count unknowable.

## What the data is not

Everything is invented. Names come from a fixed list of common
foreign given and family names; group titles and message bodies
are assembled from fixed fragments; no owner data is ever read.
Media references point at `synth/<seed>/media/...` paths with a
SHA-256 derived from the message id: they carry no real bytes
and no real keys, and nothing can fetch them. The loader maps
media rows onto the real `LiveMessage` kinds (with a small
synthetic thumbnail for photos and videos, the same stand-in the
drain bench uses) and leaves the references empty, so a media
row exercises the store payload path without pretending to be a
downloadable file.

## Loader

`crates/store/tests/perf_synthgen.rs` loads a generated dataset
into a real store and measures ingest, reopen, search and
heaviest-chat load. See `tools/perf/stress-catalog.md` for the
scenarios it serves.
