# DEX.DO Deal Inspector v5.0.0

A read-only CLI for diagnosing DEX.DO buyer journals and saved buyer transcripts.
It runs offline and accepts an explicit file path. It does not use a wallet or
issue trading, settlement, recovery or cancellation commands.

## Quick start on Linux or WSL

```sh
cargo build --release --locked
./target/release/dexdo-deal-inspector journal examples/buyer-order-v3.json
./target/release/dexdo-deal-inspector log examples/keep-open.ndjson
```

Replace the sample paths with your inputs. Both examples are synthetic.

- **Journal.** Pass the existing `note-<hash>.json` file from
  `<your DEX.DO data directory>/buyer-submits/`. The CLI recognizes ordinary BUY
  journal schemas v1 through v3. It distinguishes the buyer's own order from the
  quoted seller order and reports whether the local file holds matching records.
  A missing file gives no evidence of the deal outcome.
- **Log.** Pass a saved UTF-8 buyer transcript. The CLI recognizes buyer
  machine-event v2 and machine-error v1 rows plus selected plain-text policy
  and journal diagnostics. It reports recognized observations in file order and
  includes machine session IDs where available. A file can contain multiple
  sessions, and gaps between recognized lines remain unknown.

Add `--json` after the filename for machine-readable output. Order IDs and
amounts are strings in JSON to preserve the exact 128-bit integers. Price and
escrow fields report the raw units stored in the journal. The CLI omits
addresses, raw messages, endpoints and signatures from its report. The original
input files may still contain private data.

## Compare two saves of the same BUY attempt

```sh
./target/release/dexdo-deal-inspector compare before.json after.json --json
./target/release/dexdo-deal-inspector --version
```

The comparison accepts two local ordinary BUY journals of the same schema.
It refuses a differing submit identity, note, order book, creation time,
intent kind or recorded order terms. Match records are compared by token
contract, not array position. Output contains record statuses and counts
without printing identities, contract addresses, order IDs, amounts, or
raw payloads.

- **New records observed:** a local buyer order ID or match record was added.
- **Record gap:** an earlier order ID or match is not present in the later
  input. This does not imply cancellation or rollback.
- **Conflicting observations:** the buyer order ID or a matched contract's
  recorded order ID, tick count or price differs between files.
- **Inconclusive:** a journal's own match records conflict, so a match delta
  cannot be determined. **Same observations** means the compared fields,
  not every saved byte, agree.

The caller supplies which file is "before"; the comparison does not establish
capture chronology or current network state. Exit 0 means the comparison
was rendered, including differences; exit 2 means invalid or incompatible
input. It never submits, settles, resumes or cancels an order.

## Review a timeline of saved snapshots (v3.0.0)

`dexdo-deal-inspector timeline first.json second.json third.json --json`

Pass 2–8 local snapshots from the same BUY attempt in the order you want
to review them. The command compares consecutive pairs, preserves intermediate
changes even if the first and last files agree, and puts conflicts or gaps
ahead of new observations in its headline. It never echoes file names, wallet
addresses, order IDs, or raw inputs. An incompatible snapshot stops the review
before any report is printed. The timeline does not prove chronology or compare
non-adjacent records across gaps. Existing commands and exit codes are unchanged.

The report describes local evidence. Gateway availability, settlement and the
current on-chain outcome require independent evidence. A local match is not
a settlement confirmation, and a `buy_submitted` line is not a count of network
POST requests. The successful exit status means the file was inspected.

Inputs are regular UTF-8 files of up to 16 MiB. Logs report the first 1,000
recognized observations and count additional ones. The first version focuses on
ordinary BUY journals and transcripts. Subscription journals are outside its
supported format.

Verified against the journal and machine event definitions at the
[DEX.DO CLI PR #186 commit](https://github.com/gosh-sh/dexdo-cli/tree/baa87edcb80a4be9afca9446004c92ed106bd0a2).

## Validation for v0.1.0

- All six inspector tests passed. The release build and tests were also run
  successfully in Ubuntu on Windows Subsystem for Linux (WSL).
- The inspector was exercised against a journal and transcripts generated
  from DEX.DO CLI PR #186 tests using a simulated backend. The reports
  recognized a resume from the durable journal, the keep-open policy, and an
  ambiguous submit.
- In a separate read-only check on an existing real BUY journal, the inspector
  reported `submit_recorded` with intent `on_demand`. The v3 journal had no buyer
  order ID, no quoted seller order ID, and no recorded matches. Its SHA-256
  was identical before and after inspection. There was no correlated transcript
  for this journal, so this sample does not establish an on-chain submission,
  a fill, settlement, or a resume event.

Inputs larger than 16 MiB are rejected before reading; the read itself stays
bounded to catch a file that grows after the initial size check.
