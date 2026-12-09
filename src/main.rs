use eco_energy_workload_scheduler::{ShiftableLoad, TimeSlot, schedule_loads};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let slots = [
        TimeSlot {
            id: "evening-peak".into(),
            price_cents_per_kwh: 38,
            capacity_w: 3_000,
            duration_minutes: 60,
        },
        TimeSlot {
            id: "overnight".into(),
            price_cents_per_kwh: 7,
            capacity_w: 2_000,
            duration_minutes: 60,
        },
    ];
    let loads = [
        ShiftableLoad {
            id: "water-heater".into(),
            energy_wh: 1_500,
            max_power_w: 1_500,
            earliest_slot: 0,
            deadline_slot: 2,
        },
        ShiftableLoad {
            id: "vehicle-top-up".into(),
            energy_wh: 1_000,
            max_power_w: 1_000,
            earliest_slot: 0,
            deadline_slot: 2,
        },
    ];

    let plan = schedule_loads(&slots, &loads)?;
    for allocation in &plan.allocations {
        println!(
            "{}: {} Wh in {}",
            allocation.load_id, allocation.energy_wh, allocation.slot_id
        );
    }
    println!(
        "Scheduled {} Wh; {} load(s) have outstanding energy.",
        plan.scheduled_energy_wh,
        plan.unscheduled.len()
    );
    Ok(())
}
