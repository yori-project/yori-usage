# yori-usage

The collector for Yori's anonymous usage counts. It will take one small
report from each install on each day it is used, and turn the reports into
totals: active installs, machines, and sessions for each machine.

Nothing is built or running yet, and no release of Yori sends a report.

## What it promises

- Reports carry random IDs made only for this, and session counts. Never a
  name, path, address, key or anything typed or shown in a terminal.
- The address a report comes from is never stored.
- Reports are deleted after 90 days. Only totals are kept.
- Usage reporting can be turned off in Yori's settings.

## Licence

Apache-2.0 or MIT, at your option.
