# eco-energy-workload-scheduler

A deterministic planner for shiftable electricity demand. It places flexible
loads into allowed time slots while respecting each load's power limit and the
shared site capacity, then minimizes the tariff cost of the maximum schedulable
energy.

## What it provides

- Per-load release/deadline windows, required energy in Wh, and maximum power.
- Per-slot tariff, duration, and shared site capacity.
- A min-cost maximum-flow plan that allocates energy in whole Wh, identifies
  unmet demand, and returns a deterministic cost total.
- Input validation, bounded problem sizes, a runnable example, and tests for
  tariffs, deadlines, power caps, shared capacity, and partial schedules.

Slots are supplied in chronological order; each load's window uses a
zero-based inclusive `earliest_slot` and exclusive `deadline_slot`. Capacity
conversions round down to whole Wh so the plan never overstates available
energy. `total_cost_milli_cents` is exact at 1/1000 of a cent: tariff cents per
kWh multiplied by allocated Wh.

This is a planning library, not a grid controller. It does not forecast prices,
model device startup cycles, or send commands to equipment. A partial plan
should be reviewed by the calling energy-management system before execution.

## Run

```powershell
cargo run
```

The example prints allocations and any outstanding energy.

## Validate

```powershell
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --all-targets
```

## Architecture

Each load-to-slot edge represents energy that can be delivered in that interval.
The min-cost maximum-flow solver first maximizes total scheduled Wh, then uses
tariff cost to choose among feasible allocations. Identifier-based graph order
and tie handling keep equal-cost plans repeatable. See
[the architecture notes](docs/architecture.md) and
[project overview](docs/index.html).

## Pages

`.github/workflows/pages.yml` publishes `docs/` on pushes to `main` and on
manual dispatch. It does not configure or change repository Pages settings.
