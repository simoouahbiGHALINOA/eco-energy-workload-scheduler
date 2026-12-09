# Architecture: constrained shiftable loads

## Inputs and constraints

The caller supplies time slots in chronological order. Each slot contains an
identifier, a tariff in integer cents per kWh, shared site capacity in watts,
and duration in minutes. Each shiftable load declares required Wh, maximum
watts, and a half-open slot window: `earliest_slot..deadline_slot`.

The planner rejects malformed or duplicate identifiers, zero duration, zero
load demand or power, invalid windows, and problem sizes above 96 slots or 32
loads. Converting watts and minutes to Wh rounds down, which is conservative
for capacity commitments.

## Planning algorithm

The solver builds a capacitated flow network: source-to-load edges carry
requested Wh; load-to-slot edges encode window eligibility and per-load power;
slot-to-sink edges encode shared site capacity. Successive shortest augmenting
paths with reduced costs find a maximum-flow plan at minimum tariff cost.
Integer Wh capacities avoid floating-point tie drift. Loads and slots are
ordered by identifier, and equal-cost relaxations retain the first canonical
path, making identical inputs deterministic.

Allocations and unmet Wh are returned separately. The solver maximizes total
scheduled energy before minimizing cost; when the horizon is infeasible, the
plan can therefore contain partial loads. Tariff objective units are
`price_cents_per_kwh * energy_wh`, reported as `total_cost_milli_cents`
(1/1000 cent units).

## Boundaries

This is a bounded scheduling core, not a real-time dispatch service. It does
not enforce minimum run lengths, startup costs, ramp rates, storage constraints,
forecast uncertainty, demand charges, or device safety interlocks. Integrators
should validate partial allocations and operational constraints before sending
equipment commands.
