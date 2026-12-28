//! The missions, in order. `docs/campaign.md` tells the story behind them.

use super::{At, Beat, Do::*, Gate, Goal, Mission, Order, Part, Prop, Side, When::*};
use crate::Weapon;

pub const MISSIONS: &[Mission] = &[MORNING_CHECK];

const VALE: &str = "Vale";
const SAYE: &str = "Saye";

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
