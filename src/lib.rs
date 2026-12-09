use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

const MAX_SLOTS: usize = 96;
const MAX_LOADS: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeSlot {
    pub id: String,
    pub price_cents_per_kwh: u64,
    pub capacity_w: u32,
    pub duration_minutes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftableLoad {
    pub id: String,
    pub energy_wh: u64,
    pub max_power_w: u32,
    pub earliest_slot: usize,
    pub deadline_slot: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub load_id: String,
    pub slot_id: String,
    pub energy_wh: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnscheduledEnergy {
    pub load_id: String,
    pub energy_wh: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Schedule {
    pub allocations: Vec<Allocation>,
    pub unscheduled: Vec<UnscheduledEnergy>,
    pub scheduled_energy_wh: u64,
    pub total_cost_milli_cents: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleError {
    TooManySlots,
    TooManyLoads,
    InvalidSlotId,
    DuplicateSlotId,
    InvalidLoadId,
    DuplicateLoadId,
    ZeroSlotDuration,
    ZeroLoadEnergy,
    ZeroLoadPower,
    InvalidWindow,
    DemandOverflow,
    ArithmeticOverflow,
    InvalidReducedCost,
}

impl std::fmt::Display for ScheduleError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for ScheduleError {}

#[derive(Debug, Clone)]
struct Edge {
    to: usize,
    reverse_index: usize,
    capacity_wh: u64,
    cost: i128,
}

pub fn schedule_loads(
    slots: &[TimeSlot],
    loads: &[ShiftableLoad],
) -> Result<Schedule, ScheduleError> {
    if slots.len() > MAX_SLOTS {
        return Err(ScheduleError::TooManySlots);
    }
    if loads.len() > MAX_LOADS {
        return Err(ScheduleError::TooManyLoads);
    }

    let mut slot_ids = BTreeSet::new();
    let mut slot_capacities_wh = Vec::with_capacity(slots.len());
    for slot in slots {
        validate_id(&slot.id).map_err(|()| ScheduleError::InvalidSlotId)?;
        if !slot_ids.insert(slot.id.as_str()) {
            return Err(ScheduleError::DuplicateSlotId);
        }
        if slot.duration_minutes == 0 {
            return Err(ScheduleError::ZeroSlotDuration);
        }
        slot_capacities_wh.push(power_to_energy_wh(slot.capacity_w, slot.duration_minutes)?);
    }

    let mut load_ids = BTreeSet::new();
    let mut total_demand_wh = 0_u64;
    for load in loads {
        validate_id(&load.id).map_err(|()| ScheduleError::InvalidLoadId)?;
        if !load_ids.insert(load.id.as_str()) {
            return Err(ScheduleError::DuplicateLoadId);
        }
        if load.energy_wh == 0 {
            return Err(ScheduleError::ZeroLoadEnergy);
        }
        if load.max_power_w == 0 {
            return Err(ScheduleError::ZeroLoadPower);
        }
        if load.earliest_slot >= load.deadline_slot || load.deadline_slot > slots.len() {
            return Err(ScheduleError::InvalidWindow);
        }
        total_demand_wh = total_demand_wh
            .checked_add(load.energy_wh)
            .ok_or(ScheduleError::DemandOverflow)?;
    }

    let source = 0;
    let job_base = 1;
    let slot_base = job_base + loads.len();
    let sink = slot_base + slots.len();
    let mut graph = vec![Vec::new(); sink + 1];

    let mut load_order: Vec<usize> = (0..loads.len()).collect();
    load_order.sort_by(|left, right| loads[*left].id.cmp(&loads[*right].id));
    let mut slot_order: Vec<usize> = (0..slots.len()).collect();
    slot_order.sort_by(|left, right| slots[*left].id.cmp(&slots[*right].id));
    let mut slot_node_by_index = vec![0; slots.len()];
    for (position, slot_index) in slot_order.iter().copied().enumerate() {
        slot_node_by_index[slot_index] = slot_base + position;
    }

    let mut job_node_by_load = vec![0; loads.len()];
    for (position, load_index) in load_order.iter().copied().enumerate() {
        let job_node = job_base + position;
        job_node_by_load[load_index] = job_node;
        add_edge(&mut graph, source, job_node, loads[load_index].energy_wh, 0);
    }

    for slot_index in slot_order.iter().copied() {
        add_edge(
            &mut graph,
            slot_node_by_index[slot_index],
            sink,
            slot_capacities_wh[slot_index],
            0,
        );
    }

    let mut cheapest_slot_order = slot_order.clone();
    cheapest_slot_order.sort_by(|left, right| {
        slots[*left]
            .price_cents_per_kwh
            .cmp(&slots[*right].price_cents_per_kwh)
            .then_with(|| slots[*left].id.cmp(&slots[*right].id))
    });
    let mut allocation_edges = Vec::new();
    for load_index in load_order {
        let load = &loads[load_index];
        let job_node = job_node_by_load[load_index];
        for slot_index in cheapest_slot_order.iter().copied() {
            if slot_index < load.earliest_slot || slot_index >= load.deadline_slot {
                continue;
            }
            let load_capacity_wh =
                power_to_energy_wh(load.max_power_w, slots[slot_index].duration_minutes)?;
            let edge_capacity_wh = load
                .energy_wh
                .min(load_capacity_wh)
                .min(slot_capacities_wh[slot_index]);
            if edge_capacity_wh == 0 {
                continue;
            }

            let edge_index = graph[job_node].len();
            add_edge(
                &mut graph,
                job_node,
                slot_node_by_index[slot_index],
                edge_capacity_wh,
                i128::from(slots[slot_index].price_cents_per_kwh),
            );
            allocation_edges.push((load_index, slot_index, edge_index));
        }
    }

    let _scheduled_flow_wh = min_cost_max_flow(&mut graph, source, sink)?;
    let mut schedule = Schedule::default();
    let mut scheduled_by_load = vec![0_u64; loads.len()];
    for (load_index, slot_index, edge_index) in allocation_edges {
        let job_node = job_node_by_load[load_index];
        let edge = &graph[job_node][edge_index];
        let amount_wh = graph[edge.to][edge.reverse_index].capacity_wh;
        if amount_wh == 0 {
            continue;
        }

        scheduled_by_load[load_index] = scheduled_by_load[load_index]
            .checked_add(amount_wh)
            .ok_or(ScheduleError::ArithmeticOverflow)?;
        schedule.scheduled_energy_wh = schedule
            .scheduled_energy_wh
            .checked_add(amount_wh)
            .ok_or(ScheduleError::ArithmeticOverflow)?;
        schedule.total_cost_milli_cents = schedule
            .total_cost_milli_cents
            .checked_add(
                u128::from(amount_wh)
                    .checked_mul(u128::from(slots[slot_index].price_cents_per_kwh))
                    .ok_or(ScheduleError::ArithmeticOverflow)?,
            )
            .ok_or(ScheduleError::ArithmeticOverflow)?;
        schedule.allocations.push(Allocation {
            load_id: loads[load_index].id.clone(),
            slot_id: slots[slot_index].id.clone(),
            energy_wh: amount_wh,
        });
    }

    for (load_index, load) in loads.iter().enumerate() {
        let remaining_wh = load.energy_wh - scheduled_by_load[load_index];
        if remaining_wh > 0 {
            schedule.unscheduled.push(UnscheduledEnergy {
                load_id: load.id.clone(),
                energy_wh: remaining_wh,
            });
        }
    }
    schedule.allocations.sort_by(|left, right| {
        (&left.load_id, &left.slot_id).cmp(&(&right.load_id, &right.slot_id))
    });
    schedule
        .unscheduled
        .sort_by(|left, right| left.load_id.cmp(&right.load_id));
    debug_assert!(schedule.scheduled_energy_wh <= total_demand_wh);
    Ok(schedule)
}

fn validate_id(id: &str) -> Result<(), ()> {
    if id.trim().is_empty() || id.trim() != id || id.chars().any(char::is_control) {
        return Err(());
    }
    Ok(())
}

fn power_to_energy_wh(power_w: u32, duration_minutes: u32) -> Result<u64, ScheduleError> {
    u64::from(power_w)
        .checked_mul(u64::from(duration_minutes))
        .map(|watt_minutes| watt_minutes / 60)
        .ok_or(ScheduleError::ArithmeticOverflow)
}

fn add_edge(graph: &mut [Vec<Edge>], from: usize, to: usize, capacity_wh: u64, cost: i128) {
    let forward_reverse_index = graph[to].len();
    let reverse_reverse_index = graph[from].len();
    graph[from].push(Edge {
        to,
        reverse_index: forward_reverse_index,
        capacity_wh,
        cost,
    });
    graph[to].push(Edge {
        to: from,
        reverse_index: reverse_reverse_index,
        capacity_wh: 0,
        cost: -cost,
    });
}

fn min_cost_max_flow(
    graph: &mut [Vec<Edge>],
    source: usize,
    sink: usize,
) -> Result<u64, ScheduleError> {
    let mut total_flow_wh = 0_u64;
    let mut potential = vec![0_i128; graph.len()];

    loop {
        let mut distances = vec![None; graph.len()];
        let mut previous = vec![None; graph.len()];
        let mut queue = BinaryHeap::new();
        distances[source] = Some(0_i128);
        queue.push(Reverse((0_i128, source)));

        while let Some(Reverse((distance, node))) = queue.pop() {
            if distances[node] != Some(distance) {
                continue;
            }
            for (edge_index, edge) in graph[node].iter().enumerate() {
                if edge.capacity_wh == 0 {
                    continue;
                }
                let reduced_cost = edge
                    .cost
                    .checked_add(potential[node])
                    .and_then(|value| value.checked_sub(potential[edge.to]))
                    .ok_or(ScheduleError::ArithmeticOverflow)?;
                if reduced_cost < 0 {
                    return Err(ScheduleError::InvalidReducedCost);
                }
                let candidate = distance
                    .checked_add(reduced_cost)
                    .ok_or(ScheduleError::ArithmeticOverflow)?;
                let improves = match distances[edge.to] {
                    Some(current) => candidate < current,
                    None => true,
                };
                if improves {
                    distances[edge.to] = Some(candidate);
                    previous[edge.to] = Some((node, edge_index));
                    queue.push(Reverse((candidate, edge.to)));
                }
            }
        }

        if distances[sink].is_none() {
            break;
        }
        for (node, distance) in distances.into_iter().enumerate() {
            if let Some(distance) = distance {
                potential[node] = potential[node]
                    .checked_add(distance)
                    .ok_or(ScheduleError::ArithmeticOverflow)?;
            }
        }

        let mut flow_wh = u64::MAX;
        let mut node = sink;
        while node != source {
            let (previous_node, edge_index) =
                previous[node].ok_or(ScheduleError::InvalidReducedCost)?;
            flow_wh = flow_wh.min(graph[previous_node][edge_index].capacity_wh);
            node = previous_node;
        }
        if flow_wh == 0 {
            return Err(ScheduleError::InvalidReducedCost);
        }

        node = sink;
        while node != source {
            let (previous_node, edge_index) =
                previous[node].ok_or(ScheduleError::InvalidReducedCost)?;
            let edge = &graph[previous_node][edge_index];
            let next_node = edge.to;
            let reverse_index = edge.reverse_index;
            graph[previous_node][edge_index].capacity_wh -= flow_wh;
            graph[next_node][reverse_index].capacity_wh = graph[next_node][reverse_index]
                .capacity_wh
                .checked_add(flow_wh)
                .ok_or(ScheduleError::ArithmeticOverflow)?;
            node = previous_node;
        }
        total_flow_wh = total_flow_wh
            .checked_add(flow_wh)
            .ok_or(ScheduleError::ArithmeticOverflow)?;
    }

    Ok(total_flow_wh)
}

#[cfg(test)]
mod tests {
    use super::{
        Allocation, ScheduleError, ShiftableLoad, TimeSlot, UnscheduledEnergy, schedule_loads,
    };

    fn slot(id: &str, price: u64, capacity_w: u32, duration_minutes: u32) -> TimeSlot {
        TimeSlot {
            id: id.into(),
            price_cents_per_kwh: price,
            capacity_w,
            duration_minutes,
        }
    }

    fn load(
        id: &str,
        energy_wh: u64,
        max_power_w: u32,
        earliest_slot: usize,
        deadline_slot: usize,
    ) -> ShiftableLoad {
        ShiftableLoad {
            id: id.into(),
            energy_wh,
            max_power_w,
            earliest_slot,
            deadline_slot,
        }
    }

    #[test]
    fn assigns_flexible_energy_to_the_cheapest_feasible_slot() {
        let slots = [slot("peak", 40, 1_000, 60), slot("off-peak", 5, 1_000, 60)];
        let loads = [load("water-heater", 600, 1_000, 0, 2)];
        let plan = schedule_loads(&slots, &loads).unwrap();

        assert_eq!(
            plan.allocations,
            vec![Allocation {
                load_id: "water-heater".into(),
                slot_id: "off-peak".into(),
                energy_wh: 600,
            }]
        );
        assert!(plan.unscheduled.is_empty());
        assert_eq!(plan.scheduled_energy_wh, 600);
        assert_eq!(plan.total_cost_milli_cents, 3_000);
    }

    #[test]
    fn reroutes_flexible_load_to_preserve_a_constrained_load_window() {
        let slots = [slot("cheap", 1, 1, 60), slot("pricey", 100, 1, 60)];
        let loads = [
            load("a-flexible", 1, 1, 0, 2),
            load("b-constrained", 1, 1, 0, 1),
        ];
        let plan = schedule_loads(&slots, &loads).unwrap();
        assert_eq!(
            plan.allocations,
            vec![
                Allocation {
                    load_id: "a-flexible".into(),
                    slot_id: "pricey".into(),
                    energy_wh: 1,
                },
                Allocation {
                    load_id: "b-constrained".into(),
                    slot_id: "cheap".into(),
                    energy_wh: 1,
                },
            ]
        );
        assert_eq!(plan.scheduled_energy_wh, 2);

        let reversed_slots = [slots[1].clone(), slots[0].clone()];
        let reversed_loads = [
            load("a-flexible", 1, 1, 0, 2),
            load("b-constrained", 1, 1, 1, 2),
        ];
        assert_eq!(
            plan,
            schedule_loads(&reversed_slots, &reversed_loads).unwrap()
        );
    }

    #[test]
    fn respects_site_capacity_and_reports_partial_loads_deterministically() {
        let slots = [slot("shared-window", 10, 500, 60)];
        let loads = [load("alpha", 400, 500, 0, 1), load("beta", 400, 500, 0, 1)];
        let plan = schedule_loads(&slots, &loads).unwrap();
        assert_eq!(plan.scheduled_energy_wh, 500);
        assert_eq!(
            plan.unscheduled,
            vec![UnscheduledEnergy {
                load_id: "beta".into(),
                energy_wh: 300,
            }]
        );
        assert_eq!(
            plan,
            schedule_loads(&slots, &loads).expect("same inputs are deterministic")
        );
    }

    #[test]
    fn enforces_release_deadline_and_per_load_power_limit() {
        let slots = [
            slot("too-early", 1, 1_000, 60),
            slot("available", 20, 1_000, 60),
        ];
        let loads = [load("pump", 500, 300, 1, 2)];
        let plan = schedule_loads(&slots, &loads).unwrap();
        assert_eq!(
            plan.allocations,
            vec![Allocation {
                load_id: "pump".into(),
                slot_id: "available".into(),
                energy_wh: 300,
            }]
        );
        assert_eq!(
            plan.unscheduled,
            vec![UnscheduledEnergy {
                load_id: "pump".into(),
                energy_wh: 200,
            }]
        );
    }

    #[test]
    fn validates_identifiers_windows_and_slot_duration() {
        assert_eq!(
            schedule_loads(&[slot(" ", 1, 1_000, 60)], &[]),
            Err(ScheduleError::InvalidSlotId)
        );
        assert_eq!(
            schedule_loads(&[slot("a", 1, 1_000, 60), slot("a", 2, 1_000, 60)], &[]),
            Err(ScheduleError::DuplicateSlotId)
        );
        assert_eq!(
            schedule_loads(&[slot("a", 1, 1_000, 0)], &[]),
            Err(ScheduleError::ZeroSlotDuration)
        );
        assert_eq!(
            schedule_loads(&[slot("a", 1, 1_000, 60)], &[load("x", 10, 100, 1, 1)]),
            Err(ScheduleError::InvalidWindow)
        );
        assert_eq!(
            schedule_loads(&[slot("a", 1, 1_000, 60)], &[load("x", 0, 100, 0, 1)]),
            Err(ScheduleError::ZeroLoadEnergy)
        );
        assert_eq!(
            schedule_loads(&[slot("a", 1, 1_000, 60)], &[load("x", 10, 0, 0, 1)]),
            Err(ScheduleError::ZeroLoadPower)
        );
    }

    #[test]
    fn schedules_no_loads_as_an_empty_plan() {
        assert_eq!(
            schedule_loads(&[slot("off-peak", 5, 1_000, 60)], &[]).unwrap(),
            Default::default()
        );
    }
}
