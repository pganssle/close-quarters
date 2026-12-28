//! The missions, in order. `docs/campaign.md` tells the story behind them.

use super::{At, Beat, Do::*, Gate, Goal, Mission, Order, Part, Prop, Side, When::*};
use crate::Weapon;

pub const MISSIONS: &[Mission] = &[MORNING_CHECK, VISITING_HOURS];

const VALE: &str = "Vale";
const SAYE: &str = "Saye";
const VENN: &str = "Venn";
const PORTER: &str = "Porter";
const ORDERLY: &str = "Orderly";

/// Someone whose implant answers to the other side.
const fn soldier(name: &'static str, at: At, look: u32) -> Part {
    Part {
        name,
        side: Side::Hostile,
        at,
        look,
        health: 78.0,
        weapon: Weapon::Pistol,
        noise: None,
    }
}

// The warehouse. Saye's operator marches him into the corner of the loading
// bay, where a grille can shut him in.
const GRILLE: &[At] = &[(15, 11), (16, 11)];
const LOADING_DOOR: &[At] = &[(17, 9)];

const MORNING_CHECK: Mission = Mission {
    title: "Morning check",
    map: 0,
    start: (1, 13),
    facing: (11, 13),
    gates: &[
        ((15, 11), Gate::Grille, true),
        ((16, 11), Gate::Grille, true),
        ((17, 9), Gate::Door, false),
    ],
    props: &[(Prop::Switch, (16, 8))],
    stretchers: &[],
    mercy: 0.5,
    cast: &[
        Part {
            name: SAYE,
            side: Side::Captive,
            // On a crate, from where he can shoot over Vale's head.
            at: (11, 12),
            look: 21,
            health: 100.0,
            weapon: Weapon::Pistol,
            noise: None,
        },
        Part {
            // Two hits. Whoever lands the first can land the second.
            health: 52.0,
            ..soldier("First", (13, 11), 5)
        },
        soldier("Second", (2, 9), 9),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[Enter(SAYE, Order::Wait)],
        },
        Beat {
            name: "hello",
            when: &[After("wake", 2.8)],
            then: &[Say(
                VALE,
                "Doc? Would you mind taking my finger off the trigger?",
            )],
        },
        Beat {
            name: "taps",
            when: &[After("hello", 0.5), Quiet],
            then: &[Sound("taps", None)],
        },
        Beat {
            name: "duck",
            when: &[After("taps", 0.9)],
            then: &[Call(SAYE, "Duck!")],
        },
        // TODO: once Vale can duck, let this one hit whoever did not.
        Beat {
            name: "shot",
            when: &[After("duck", 0.9)],
            then: &[ShootOver(SAYE)],
        },
        Beat {
            name: "marched off",
            when: &[After("shot", 1.0)],
            then: &[
                Say(VALE, "That's Saye. Don't hit him."),
                Order(
                    SAYE,
                    Order::Go(&[(13, 12), (13, 10), (15, 10), (15, 12)], 1.0),
                ),
                Goal("Reach the loading bay", Goal::At((15, 9))),
            ],
        },
        Beat {
            name: "cornered",
            when: &[After("marched off", 0.0), Arrived(SAYE)],
            then: &[Order(SAYE, Order::Warn)],
        },
        // Someone steps into the aisle, and gives Vale's eyes time to find
        // them and the player time to notice.
        Beat {
            name: "aisle",
            when: &[After("marched off", 1.0), In(((5, 8), (13, 13)))],
            then: &[Enter("First", Order::Go(&[(13, 13), (9, 13)], 0.7))],
        },
        Beat {
            name: "",
            when: &[Any(&[After("aisle", 11.0), Hurt("First")])],
            then: &[Order("First", Order::Hunt)],
        },
        Beat {
            name: "past the aisle",
            when: &[
                After("aisle", 0.0),
                Any(&[Down("First"), In(((13, 8), (16, 10)))]),
            ],
            then: &[Checkpoint],
        },
        // The other one comes round behind, across the picture.
        Beat {
            name: "behind",
            when: &[After("past the aisle", 1.0)],
            then: &[Enter("Second", Order::Go(&[(2, 11), (6, 12)], 0.8))],
        },
        Beat {
            name: "",
            when: &[
                After("behind", 0.0),
                Any(&[Arrived("Second"), Hurt("Second"), After("behind", 9.0)]),
            ],
            then: &[Order("Second", Order::Hunt)],
        },
        Beat {
            name: "bay",
            when: &[After("past the aisle", 0.0), In(((13, 8), (16, 10)))],
            then: &[Goal("Shut the grille", Goal::At((16, 8)))],
        },
        Beat {
            name: "shut",
            when: &[After("cornered", 0.0), In(((16, 8), (16, 8)))],
            then: &[
                Order(SAYE, Order::Wait),
                Shut(GRILLE),
                Goal("", Goal::Nowhere),
                Say(SAYE, "I can feel the kick. I can't let go."),
                Say(VALE, "Two taps if they move you, Kit. I'll hear it."),
            ],
        },
        Beat {
            name: "door",
            when: &[After("shut", 0.5), Quiet],
            then: &[
                Open(LOADING_DOOR),
                Goal("Leave the armoury", Goal::At((17, 9))),
            ],
        },
        Beat {
            name: "",
            when: &[After("door", 0.0), In(((17, 9), (17, 9)))],
            then: &[Win],
        },
        Beat {
            name: "",
            when: &[Down(SAYE)],
            then: &[Fail("Saye is dead")],
        },
    ],
};

// The garden, from south to north: crates, the middle of the pool, crates
// again, and the doors of the hospital. Walls in the four corners look like
// arches from the path, and hide whoever comes through them.

const WARD_DOORS: &[At] = &[(9, 0)];

/// Unarmed, and in the way of every shot.
const fn crew(name: &'static str, at: At, look: u32, noise: Option<&'static str>) -> Part {
    Part {
        name,
        side: Side::Friend,
        at,
        look,
        health: 100.0,
        weapon: Weapon::Knife,
        noise,
    }
}

const VISITING_HOURS: Mission = Mission {
    title: "Visiting hours",
    map: 1,
    start: (10, 13),
    facing: (10, 14),
    gates: &[((9, 0), Gate::Door, false)],
    props: &[
        (Prop::Stretcher, (6, 1)),
        (Prop::Stretcher, (7, 1)),
        (Prop::Stretcher, (12, 1)),
    ],
    stretchers: &[(PORTER, ORDERLY)],
    mercy: 0.5,
    cast: &[
        crew(PORTER, (9, 10), 33, None),
        crew(ORDERLY, (9, 11), 34, Some("wheels")),
        soldier("Southwest", (2, 12), 12),
        soldier("Southeast", (17, 12), 13),
        soldier("Northwest", (1, 2), 14),
        soldier("Northeast", (17, 2), 15),
        soldier("Last", (2, 12), 16),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[
                Enter(PORTER, Order::Wait),
                Enter(ORDERLY, Order::Follow(PORTER, 2.2)),
            ],
        },
        Beat {
            name: "crates",
            when: &[After("wake", 2.8)],
            then: &[
                Say(PORTER, "Middle of the pool next. We move when you do."),
                Goal("Cover the stretcher crew", Goal::Someone(PORTER)),
            ],
        },
        // The first ambush, from both arches in the south.
        Beat {
            name: "first ambush",
            when: &[After("crates", 3.5)],
            then: &[Enter("Southwest", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[
                After("first ambush", 2.0),
                Any(&[Down("Southwest"), After("first ambush", 9.0)]),
            ],
            then: &[Enter("Southeast", Order::Hunt)],
        },
        Beat {
            name: "to the pool",
            when: &[Down("Southwest"), Down("Southeast"), Near(PORTER, 9.0)],
            then: &[Order(PORTER, Order::Go(&[(9, 7)], 0.5))],
        },
        Beat {
            name: "pool",
            when: &[
                After("to the pool", 0.0),
                Arrived(PORTER),
                Near(PORTER, 6.0),
            ],
            then: &[Checkpoint, Say(PORTER, "Far bank. Where the crates are.")],
        },
        // The second one is on both flanks, and then behind them again.
        Beat {
            name: "to the bank",
            when: &[After("pool", 3.0)],
            then: &[
                Order(PORTER, Order::Go(&[(9, 4)], 0.4)),
                Enter("Northwest", Order::Hunt),
            ],
        },
        Beat {
            name: "",
            when: &[
                After("to the bank", 3.0),
                Any(&[Down("Northwest"), After("to the bank", 10.0)]),
            ],
            then: &[Enter("Northeast", Order::Hunt)],
        },
        Beat {
            name: "rear",
            when: &[Down("Northwest"), Down("Northeast")],
            then: &[Enter("Last", Order::Hunt)],
        },
        Beat {
            name: "bank",
            when: &[After("to the bank", 0.0), Arrived(PORTER), Down("Last")],
            then: &[Call(PORTER, "Doors. Don't stop.")],
        },
        Beat {
            name: "to the doors",
            when: &[After("bank", 1.0), Near(PORTER, 9.0)],
            then: &[Order(PORTER, Order::Go(&[(9, 1)], 0.6))],
        },
        Beat {
            name: "doors",
            when: &[
                After("to the doors", 0.0),
                Arrived(PORTER),
                Near(PORTER, 6.0),
            ],
            then: &[
                Goal("", Goal::Nowhere),
                Say(VENN, "Set him down there. Ward nine."),
                Say(VENN, "Nine. Nine again."),
                Say(VENN, "They're all tagged for the same ward."),
                Say(VALE, "They can't be. He was on the far bank when he fell."),
                Say(VENN, "Come inside, Corporal. Bring your medic."),
            ],
        },
        Beat {
            name: "inside",
            when: &[After("doors", 1.0), Quiet],
            then: &[Open(WARD_DOORS), Goal("Go inside", Goal::At((9, 0)))],
        },
        Beat {
            name: "",
            when: &[After("inside", 0.0), In(((9, 0), (9, 0)))],
            then: &[Win],
        },
        Beat {
            name: "",
            when: &[Any(&[Down(PORTER), Down(ORDERLY)])],
            then: &[Fail("The stretcher crew is down")],
        },
    ],
};
