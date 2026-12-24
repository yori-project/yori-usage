# yori-usage

The collector for Yori's anonymous usage counts. It takes one small report
from each install on each day it is used, and turns the reports into totals:
active installs, machines, and sessions for each machine.

Yori 0.1.29 is the first release that reports to it, and 0.1.31 the first that
also sends systems and releases. What the app sends, and how
to turn it off, is in its
[privacy policy](https://github.com/yori-project/yori/blob/main/docs/PRIVACY.md).

## What it promises

- Reports carry random IDs made only for this, session counts, which of macOS,
  Linux and Windows runs, and which release of Yori. Never a system's version
  or a machine's model, nor a name, path, address, key or anything typed or
  shown in a terminal.
- The address a report comes from is never stored or logged. It is held in
  memory for up to an hour, or until the next report after that, to limit how
  many reports one sender can make.
- Reports are deleted after 90 days. Only totals are kept.
- Nothing stored can be read through the public service: it only takes
  reports.
- Usage reporting can be turned off in Yori's settings.

## What is stored

In Firestore, and nowhere else:

| Collection | A document | Holds | Kept |
|---|---|---|---|
| `reports` | `<day>-<install>`: one for an install and UTC day, the last to arrive | the install's ID, each machine's ID and session count, the system and release of each where said, the day, and when it expires (`expires`) | until the end of the 90th day after its day, then deleted by Firestore, typically within a day |
| `totals` | `day-2026-12-23`, `week-2026-12-21` (its Monday) or `month-2026-12` | the counts below | for good |

Firestore also stamps each document with the time it was written.

A report, sent as `POST /v2/report`:

```json
{
  "install": "9f2c0000000000000000000000000001",
  "system": "macos",
  "version": "0.1.31",
  "machines": [
    { "id": "41ab0000000000000000000000000001", "sessions": 3, "system": "linux", "version": "0.1.31" },
    { "id": "c07d0000000000000000000000000001" },
    { "sessions": 12 }
  ]
}
```

A machine without `sessions` wasn't reached, and one without `id` never told
one. `system` and `version` are left out where they aren't known, and `version`
for a build that isn't a release. The answer is `204`, or, with nothing stored: `400` for anything but
exactly this shape (IDs are 32 lowercase hex digits, at most 256 machines, at
most 100,000 sessions each, `system` is `macos`, `linux` or `windows`, and
`version` three numbers of at most five digits joined by dots), `413` for more than 32 KiB, `429` past 300
reports an hour from one address, `503` when the store fails.

Releases before 0.1.31 send `POST /v1/report`: the same without `system` and
`version`, which are refused there. The two are stored alike, share the limit,
and leave one report for an install and day, the last to arrive.

Totals are estimates, as anyone can send a false report:

- **Installs**, and **people**: installs that reported the same machine are
  taken for one person's.
- **Machines** with an ID, and those without one in each install's last report
  of the period.
- **Machines per person** and **sessions per machine**: how many had none, one,
  two and so on, and the median. A machine has its highest count of the
  period.
- **By system** and **by release**, for installs and for machines: how many ran
  each, and how many said none. An install counts as its last report of the
  period says. A machine with an ID has the release of the last report that
  reached it, even if that says none, and the last system any report says; of
  two reports on one day, the one with the higher install ID is the later. A
  machine without an ID counts as its install's last report says, with no
  release if it wasn't reached. The 20 releases with the most are listed,
  newest first, and the rest are added up as "other".
- **Came back**: how many installs of the period before are in this one.

## Running it

One program, `yori-usage`, with three commands:

- `collect` is the web service, on `$PORT`.
- `totals` is a job to run once a day. It computes, stores and prints the
  totals of every finished day, week and month that has reports and no totals
  yet. For a day it also prints how many installs were new, among the reports
  still kept.
- `dashboard` is a page of the totals for the owner, on `$PORT`, computed anew
  each time it is opened, with the day, week and month so far. It shows counts
  only, never an ID, and asks nobody who they are: run it on a private network,
  never beside `collect`.

On Google Cloud they use the `(default)` Firestore database of the project
they run in, as the service account they run as. Deploy them from one image. A
`totals` from before `/v2/report` can't read a report that says a system or
release, so don't go back to one while such reports are kept.

Elsewhere, such as on a Kubernetes cluster at home, no key is needed. The
program's host signs it a short-lived token, and
[Workload Identity Federation](https://docs.cloud.google.com/iam/docs/workload-identity-federation-with-kubernetes)
swaps that for one of Google's. Set all three:

- `GOOGLE_CLOUD_PROJECT`: the project whose Firestore to use.
- `GOOGLE_IDENTITY_PROVIDER`: the provider that trusts the host, as
  `//iam.googleapis.com/projects/<number>/locations/global/workloadIdentityPools/<pool>/providers/<provider>`.
- `HOST_TOKEN_FILE`: the file the host keeps the token in.

`dashboard` only reads: give it `datastore.entities.get` and
`datastore.entities.list`, and nothing else.

To try it on your own machine, with Google's Firestore emulator:

```sh
docker run --rm --publish 127.0.0.1:8918:8080 \
  gcr.io/google.com/cloudsdktool/google-cloud-cli:emulators \
  gcloud emulators firestore start --host-port=0.0.0.0:8080

export FIRESTORE_EMULATOR_HOST=127.0.0.1:8918
PORT=8080 cargo run -- collect
curl --data '{"install":"9f2c0000000000000000000000000001","system":"linux","machines":[]}' http://127.0.0.1:8080/v2/report
cargo run -- totals
PORT=8081 cargo run -- dashboard   # then open http://127.0.0.1:8081
```

## Checking a change

With the emulator running and `FIRESTORE_EMULATOR_HOST` set as above:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test -- --include-ignored   # without the emulator: cargo test
cargo deny check
docker build --tag yori-usage .
```

## Licence

Apache-2.0 or MIT, at your option.
