# Command-Line Wallet: Rewind to the Last Common Block After a Reorg

Only `anoma-wallet scan` changes (spec 001, contracts/cli.md). It takes no new option.

## Text output

After a scan with a rewind, the command prints one of these lines in place of the line of today:

- `the chain had a reorg: the wallet read it again from block <first_block>`
- `the chain had a reorg: the wallet read it again from the deployment block`

## JSON output

| Key | Type | Value |
| --- | --- | --- |
| `reorged` | boolean | Kept: true if the scan rewound. |
| `rewindFrom` | number or `null` | New: `Rewind::first_block`, or `null` with no rewind. |
| `rewindFromDeployment` | boolean | New: `Rewind::from_deployment`, or false with no rewind. |

The other keys do not change.
