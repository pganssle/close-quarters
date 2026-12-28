//! The missions, in order. `docs/campaign.md` tells the story behind them.

use super::{Area, At, Beat, Do::*, Gate, Goal, Mission, Order, Part, Prop, Side, When::*};
use crate::{Map, Weapon};

pub const MISSIONS: &[Mission] = &[
    MORNING_CHECK,
    VISITING_HOURS,
    THE_LONG_WAY_HOME,
    LOST_PROPERTY,
    RIGHT_OF_WAY,
    DISCHARGE,
];

const VALE: &str = "Vale";
const SAYE: &str = "Saye";
const VENN: &str = "Venn";
const CLERK: &str = "Clerk";
const RUSK: &str = "Rusk";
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
    rails: &[],
    presses: None,
    truck: &[],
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
    rails: &[],
    presses: None,
    truck: &[],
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

// The rooftops, from the south round the eastern stairwells to the laundry in
// the northwest. The metal span in the middle is the last crossing. The rifle
// is off to the west.

const PHONE: At = (8, 1);

const THE_LONG_WAY_HOME: Mission = Mission {
    title: "The long way home",
    map: 2,
    start: (10, 12),
    facing: (10, 11),
    gates: &[],
    props: &[(Prop::Telephone, PHONE)],
    rails: &[],
    presses: None,
    truck: &[],
    stretchers: &[],
    mercy: 0.5,
    cast: &[
        soldier("Walkway", (18, 10), 41),
        soldier("Stairwell", (16, 2), 42),
        soldier("Across", (9, 13), 43),
        soldier("Wave 1", (5, 8), 44),
        soldier("Wave 2", (15, 8), 45),
        soldier("Wave 3", (12, 1), 46),
        soldier("Wave 4", (1, 8), 47),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[],
        },
        Beat {
            name: "start",
            when: &[After("wake", 2.8)],
            then: &[
                Say(
                    VENN,
                    "This was my way out, Corporal. You're walking it backwards.",
                ),
                Goal("Reach the east stairs", Goal::At((18, 11))),
            ],
        },
        Beat {
            name: "",
            when: &[After("start", 1.0), Quiet],
            then: &[Say(
                VALE,
                "There's a rifle in the southwest corner. Long way round.",
            )],
        },
        // Whoever this is has to cross the metal to get to Vale.
        Beat {
            name: "",
            when: &[Any(&[In(((12, 10), (16, 13))), After("start", 40.0)])],
            then: &[Enter("Walkway", Order::Hunt)],
        },
        Beat {
            name: "stairs",
            when: &[After("start", 0.0), In(((18, 9), (19, 12)))],
            then: &[
                Checkpoint,
                Say(VENN, "Now north, between the stairwells."),
                Goal("Reach the last crossing", Goal::At((15, 7))),
            ],
        },
        Beat {
            name: "",
            when: &[After("stairs", 1.0)],
            then: &[Enter("Stairwell", Order::Hunt)],
        },
        Beat {
            name: "crossing",
            when: &[After("stairs", 0.0), In(((14, 6), (16, 8)))],
            then: &[
                Goal("", Goal::Nowhere),
                Call(VENN, "The phone's on the laundry wall. Ask for the—"),
            ],
        },
        Beat {
            name: "outage",
            when: &[After("crossing", 2.4)],
            then: &[
                Radio(false),
                Sound("static", None),
                Say(
                    VALE,
                    "She's gone. It's all right. I know the way from here.",
                ),
            ],
        },
        Beat {
            name: "count",
            when: &[After("outage", 1.5), Quiet, Down("Stairwell")],
            then: &[
                Checkpoint,
                Call(VALE, "Twenty paces. Straight along the metal."),
                Goal("Follow Vale's count", Goal::At((7, 6))),
            ],
        },
        Beat {
            name: "",
            when: &[After("count", 1.0), In(((11, 6), (13, 7)))],
            then: &[Call(VALE, "Fifteen.")],
        },
        Beat {
            name: "",
            when: &[After("count", 1.0), In(((9, 6), (10, 7)))],
            then: &[Call(VALE, "Five.")],
        },
        Beat {
            name: "across",
            when: &[After("count", 0.0), In(((7, 6), (12, 7)))],
            then: &[Enter("Across", Order::Guard((9, 10)))],
        },
        Beat {
            name: "roof",
            when: &[After("across", 0.0), In(((7, 3), (8, 6)))],
            then: &[
                Call(VALE, "Here. The phone's on the north wall."),
                Goal("Reach the phone", Goal::At(PHONE)),
            ],
        },
        // Whoever stayed behind comes along for the defence.
        Beat {
            name: "ring",
            when: &[After("count", 0.0), In((PHONE, PHONE))],
            then: &[
                Checkpoint,
                Repeat("ring", PHONE, 4.0),
                Call(VALE, "It's ringing. Watch the stairs."),
                Goal("Hold the roof", Goal::Nowhere),
                Order("Across", Order::Hunt),
            ],
        },
        Beat {
            name: "",
            when: &[After("ring", 4.0)],
            then: &[Enter("Wave 1", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[After("ring", 14.0)],
            then: &[Enter("Wave 2", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[After("ring", 25.0)],
            then: &[Enter("Wave 3", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[After("ring", 33.0)],
            then: &[Enter("Wave 4", Order::Hunt)],
        },
        Beat {
            name: "answer",
            when: &[
                After("ring", 42.0),
                Down("Wave 1"),
                Down("Wave 2"),
                Down("Wave 3"),
                Down("Wave 4"),
                Quiet,
            ],
            then: &[
                Hush,
                Sound("lift", Some(PHONE)),
                Goal("", Goal::Nowhere),
                Say(CLERK, "River gates. Make it quick."),
                Say(RUSK, "Nobody crosses that bridge until I—"),
                Say(VALE, "That's Rusk."),
                Say(RUSK, "—give the word. Hold it."),
                Say(CLERK, "Who is this?"),
                Say(VALE, "Wrong number."),
            ],
        },
        Beat {
            name: "radio",
            when: &[After("answer", 1.0), Quiet],
            then: &[
                Radio(true),
                Sound("static", None),
                Say(VENN, "Corporal? I lost you."),
                Say(VALE, "It's Rusk. He's keeping the bridge."),
            ],
        },
        Beat {
            name: "",
            when: &[After("radio", 1.0), Quiet],
            then: &[Win],
        },
    ],
};

// The laundry: three aisles from west to east, joined by two gaps in the
// racks that the sheets come through. The register is in the cage behind the
// middle aisle, and the key to that on the south wall.

const KEY: At = (12, 11);
const CAGE_DOOR: At = (17, 6);
const REGISTER: At = (19, 6);

const LOST_PROPERTY: Mission = Mission {
    title: "Lost property",
    map: Map::LAUNDRY,
    start: (1, 6),
    facing: (4, 6),
    gates: &[(CAGE_DOOR, Gate::Grille, false)],
    props: &[(Prop::Key, KEY), (Prop::Register, REGISTER)],
    rails: &[((8, 1), (8, 11)), ((14, 11), (14, 1))],
    presses: Some((11, 6)),
    truck: &[],
    stretchers: &[],
    mercy: 0.5,
    cast: &[
        soldier("Top aisle", (19, 3), 61),
        soldier("Middle aisle", (15, 2), 62),
        soldier("Bottom aisle", (19, 9), 63),
        soldier("West", (1, 1), 64),
        soldier("Door 1", (1, 10), 65),
        soldier("Door 2", (19, 3), 66),
        soldier("Door 3", (1, 2), 67),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[],
        },
        Beat {
            name: "start",
            when: &[After("wake", 2.8)],
            then: &[
                Say(
                    VENN,
                    "The ward register went down with the linen. It's on paper.",
                ),
                Goal("Reach the dispatch cage", Goal::At((16, 6))),
            ],
        },
        Beat {
            name: "",
            when: &[After("start", 3.0)],
            then: &[Enter("Top aisle", Order::Hunt)],
        },
        // Seen between two sheets, if at all.
        Beat {
            name: "",
            when: &[After("start", 1.0)],
            then: &[Enter("Middle aisle", Order::Guard((15, 5)))],
        },
        Beat {
            name: "",
            when: &[After("wake", 13.2)],
            then: &[Say(VALE, "That's the bell. We won't hear a thing now.")],
        },
        Beat {
            name: "locked",
            when: &[After("start", 0.0), In(((15, 5), (16, 7)))],
            then: &[
                Checkpoint,
                Sound("click", Some(CAGE_DOOR)),
                Call(VALE, "Locked. The key used to hang on the south wall."),
                Goal("Find the key", Goal::At(KEY)),
            ],
        },
        Beat {
            name: "",
            when: &[After("locked", 2.0)],
            then: &[Enter("Bottom aisle", Order::Hunt)],
        },
        Beat {
            name: "key",
            when: &[After("locked", 0.0), In((KEY, KEY))],
            then: &[
                Sound("pickup", Some(KEY)),
                Goal("Open the cage", Goal::At((16, 6))),
                Enter("West", Order::Hunt),
            ],
        },
        Beat {
            name: "open",
            when: &[After("key", 0.0), In(((16, 6), (16, 6)))],
            then: &[
                Open(&[CAGE_DOOR]),
                Goal("Reach the register", Goal::At(REGISTER)),
            ],
        },
        Beat {
            name: "read",
            when: &[After("open", 0.0), In((REGISTER, REGISTER))],
            then: &[
                Checkpoint,
                Goal("Hold the door", Goal::Nowhere),
                Order("Top aisle", Order::Hunt),
                Order("Middle aisle", Order::Hunt),
                Say(VALE, "Got it. Ward two. Six beds, east side."),
            ],
        },
        Beat {
            name: "",
            when: &[After("read", 5.0)],
            then: &[Enter("Door 1", Order::Hunt), Say(VENN, "Two. Go on.")],
        },
        Beat {
            name: "",
            when: &[After("read", 10.0)],
            then: &[Say(VALE, "Ward five. Third Company. That's us.")],
        },
        Beat {
            name: "",
            when: &[After("read", 16.0)],
            then: &[Enter("Door 2", Order::Hunt), Say(VENN, "Five. Next.")],
        },
        Beat {
            name: "",
            when: &[After("read", 24.0)],
            then: &[
                Enter("Door 3", Order::Hunt),
                Say(VALE, "Ward eleven. K. Saye."),
            ],
        },
        Beat {
            name: "last number",
            when: &[
                After("read", 32.0),
                Down("Door 1"),
                Down("Door 2"),
                Down("Door 3"),
            ],
            then: &[
                Say(VENN, "Eleven. That's the last one."),
                Goal("", Goal::Nowhere),
                Checkpoint,
            ],
        },
        Beat {
            name: "taps",
            when: &[After("last number", 1.0), Quiet],
            then: &[Sound("taps", None)],
        },
        Beat {
            name: "saye",
            when: &[After("taps", 1.0)],
            then: &[
                Say(SAYE, "It's me. He's walking me to the bridge."),
                Say(SAYE, "I've got a charge on my back."),
                Say(SAYE, "Tell me when I get there. I've shut my eyes."),
                Say(VALE, "I'll tell you."),
            ],
        },
        Beat {
            name: "",
            when: &[After("saye", 1.0), Quiet],
            then: &[Win],
        },
    ],
};

// The river gates. A truck drives along the northern track to the bridge in
// the east, and Saye is walked along the southern one behind it. A barrier can
// stop him at the gatehouse, and another one at the weigh station.

const GATE_CONTROL: At = (12, 1);
const WEIGH_STATION: At = (21, 5);
const FIRST_BARRIER: &[At] = &[(13, 7), (13, 8)];
const SECOND_BARRIER: &[At] = &[(20, 7), (20, 8)];

const RIGHT_OF_WAY: Mission = Mission {
    title: "Right of way",
    map: Map::RIVER_GATES,
    start: (1, 12),
    facing: (4, 12),
    gates: &[
        ((13, 7), Gate::Barrier, true),
        ((13, 8), Gate::Barrier, true),
        ((20, 7), Gate::Barrier, true),
        ((20, 8), Gate::Barrier, true),
    ],
    props: &[(Prop::Switch, GATE_CONTROL), (Prop::Switch, WEIGH_STATION)],
    rails: &[],
    presses: None,
    truck: &[(1, 7), (26, 7)],
    stretchers: &[],
    mercy: 0.5,
    cast: &[
        Part {
            name: SAYE,
            side: Side::Captive,
            at: (1, 8),
            look: 21,
            health: 100.0,
            weapon: Weapon::Rifle,
            noise: None,
        },
        soldier("Booths", (9, 7), 81),
        soldier("Walk", (24, 12), 82),
        soldier("Yard", (24, 2), 83),
        soldier("Gatehouse", (7, 2), 84),
        soldier("Escort 1", (1, 7), 85),
        soldier("Escort 2", (1, 8), 86),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[Enter("Booths", Order::Guard((10, 8)))],
        },
        Beat {
            name: "start",
            when: &[After("wake", 2.8)],
            then: &[
                Say(
                    VALE,
                    "The gatehouse works both barriers. Through the booths, or along the wall.",
                ),
                Goal("Reach the gatehouse", Goal::At((14, 2))),
            ],
        },
        Beat {
            name: "",
            when: &[After("start", 4.0)],
            then: &[Enter("Walk", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[Any(&[In(((14, 5), (19, 12))), After("start", 40.0)])],
            then: &[Enter("Yard", Order::Hunt)],
        },
        Beat {
            name: "",
            when: &[In(((14, 1), (26, 10)))],
            then: &[Enter("Gatehouse", Order::Guard((9, 2)))],
        },
        Beat {
            name: "gatehouse",
            when: &[In(((6, 1), (16, 3))), Down("Gatehouse")],
            then: &[
                Goal("Reach the controls", Goal::At(GATE_CONTROL)),
                Control("Drop the barrier", (GATE_CONTROL, GATE_CONTROL)),
                Order("Booths", Order::Hunt),
                Checkpoint,
            ],
        },
        // The truck is well past the barrier when Saye still has some way to go.
        Beat {
            name: "convoy",
            when: &[
                After("gatehouse", 1.0),
                Any(&[In((GATE_CONTROL, GATE_CONTROL)), After("gatehouse", 20.0)]),
            ],
            then: &[
                Drive,
                Goal("Let the truck through. Stop Saye.", Goal::At(GATE_CONTROL)),
            ],
        },
        Beat {
            name: "saye",
            when: &[After("convoy", 5.0)],
            then: &[
                Enter(SAYE, Order::Go(&[(26, 8)], 0.42)),
                Sound("taps", None),
            ],
        },
        Beat {
            name: "",
            when: &[After("saye", 2.0)],
            then: &[
                Say(VALE, "Two taps. He's behind the truck."),
                Enter("Escort 1", Order::Follow(SAYE, 3.2)),
            ],
        },
        Beat {
            name: "",
            when: &[After("saye", 3.5)],
            then: &[Enter("Escort 2", Order::Follow("Escort 1", 1.8))],
        },
        Beat {
            name: "",
            when: &[After("saye", 8.0)],
            then: &[SoundOf(SAYE, "taps")],
        },
        Beat {
            name: "",
            when: &[After("saye", 13.0)],
            then: &[SoundOf(SAYE, "taps")],
        },
        Beat {
            name: "",
            when: &[After("convoy", 0.0), Pressed, Truck(((0, 7), (14, 8)))],
            then: &[Shut(FIRST_BARRIER), Fail("The truck is blocking the way")],
        },
        Beat {
            name: "stopped at the gatehouse",
            when: &[
                Pressed,
                Truck(((15, 7), (26, 8))),
                There(SAYE, ((1, 7), (12, 8))),
            ],
            then: &[Shut(FIRST_BARRIER)],
        },
        Beat {
            name: "slipped through",
            when: &[There(SAYE, ((14, 7), (26, 8)))],
            then: &[
                Control("Drop the barrier", (WEIGH_STATION, WEIGH_STATION)),
                Goal("Reach the weigh station", Goal::At(WEIGH_STATION)),
                Call(
                    VALE,
                    "He's through. There's another one at the weigh station.",
                ),
            ],
        },
        Beat {
            name: "stopped at the weigh station",
            when: &[
                After("slipped through", 0.0),
                Pressed,
                There(SAYE, ((14, 7), (19, 8))),
            ],
            then: &[Shut(SECOND_BARRIER)],
        },
        Beat {
            name: "stopped",
            when: &[Any(&[
                After("stopped at the gatehouse", 0.0),
                After("stopped at the weigh station", 0.0),
            ])],
            then: &[
                NoControl,
                Order(SAYE, Order::Wait),
                Order("Escort 1", Order::Hunt),
                Order("Escort 2", Order::Hunt),
                Goal("Cover Saye", Goal::Someone(SAYE)),
                Checkpoint,
            ],
        },
        // In case the barrier was faster than they were.
        Beat {
            name: "",
            when: &[After("stopped", 0.0), After("saye", 4.0)],
            then: &[
                Order("Escort 1", Order::Hunt),
                Order("Escort 2", Order::Hunt),
            ],
        },
        Beat {
            name: "register",
            when: &[After("stopped", 2.0), Down("Escort 1"), Down("Escort 2")],
            then: &[
                Goal("", Goal::Nowhere),
                Say(
                    VENN,
                    "Ward eleven. K. Saye. I'm putting him back where he belongs.",
                ),
            ],
        },
        Beat {
            name: "free",
            when: &[After("register", 1.0), Quiet],
            then: &[Side(SAYE, Side::Friend), SoundOf(SAYE, "clatter")],
        },
        Beat {
            name: "",
            when: &[After("free", 1.2)],
            then: &[Say(VALE, "You can open your eyes, Kit.")],
        },
        Beat {
            name: "unloaded",
            when: &[After("free", 2.0), Quiet],
            then: &[SoundOf(SAYE, "reload")],
        },
        Beat {
            name: "asked",
            when: &[After("unloaded", 1.8)],
            then: &[
                Say(SAYE, "It's empty. Where do you need me?"),
                Say(VALE, "The exchange. You're driving."),
            ],
        },
        Beat {
            name: "",
            when: &[After("asked", 1.0), Quiet],
            then: &[Win],
        },
        Beat {
            name: "",
            when: &[There(SAYE, ((25, 7), (26, 8)))],
            then: &[Fail("Saye is on the bridge")],
        },
        Beat {
            name: "",
            when: &[Down(SAYE)],
            then: &[Fail("Saye is dead")],
        },
    ],
};

// The exchange in the old surgical ward. A railing with the steps in its
// middle divides the gallery in the north from the ward. The other way up is
// the stairwell in the west, with a fire door at either end.

const STEPS: &[At] = &[(10, 4), (11, 4)];
const FIRE_DOORS: &[At] = &[(4, 1), (4, 8)];
const STAIRWELL: Area = ((1, 1), (3, 10));
const GALLERY: Area = ((5, 1), (18, 3));
const EVERYWHERE: Area = ((0, 0), (99, 99));
/// How Rusk's reserve gets to the gallery once the steps are shut.
const UPSTAIRS: &[At] = &[(5, 8), (2, 8), (2, 3)];

/// Out of the way, once they can go where they like.
const OUTSIDE: Order = Order::Go(&[(10, 10), (15, 13)], 0.5);

const DISCHARGE: Mission = Mission {
    title: "Discharge",
    map: Map::EXCHANGE,
    start: (10, 13),
    facing: (10, 11),
    gates: &[
        ((10, 4), Gate::Grille, true),
        ((11, 4), Gate::Grille, true),
        ((4, 1), Gate::Door, true),
        ((4, 8), Gate::Door, true),
    ],
    props: &[(Prop::Switchboard, (11, 1))],
    rails: &[],
    presses: None,
    truck: &[],
    stretchers: &[],
    mercy: 0.45,
    cast: &[
        Part {
            health: 200.0,
            ..crew(VENN, (7, 13), 118, None)
        },
        Part {
            health: 200.0,
            ..crew(SAYE, (13, 13), 21, None)
        },
        soldier("Ward 1", (6, 6), 91),
        soldier("Ward 2", (17, 9), 92),
        soldier("Two 1", (6, 12), 93),
        soldier("Two 2", (16, 12), 94),
        soldier("Five 1", (2, 10), 95),
        soldier("Five 2", (16, 12), 96),
        soldier("Eight 1", (6, 12), 97),
        soldier("Eight 2", (2, 10), 98),
        soldier("Reserve 1", (6, 12), 101),
        soldier("Reserve 2", (6, 13), 102),
        soldier("Reserve 3", (16, 12), 103),
    ],
    beats: &[
        Beat {
            name: "wake",
            when: &[],
            then: &[
                Enter(VENN, Order::Wait),
                Enter(SAYE, Order::Wait),
                Enter("Ward 1", Order::Guard((7, 7))),
                Enter("Ward 2", Order::Guard((15, 7))),
            ],
        },
        Beat {
            name: "start",
            when: &[After("wake", 2.8)],
            then: &[
                Say(SAYE, "Ambulance entrance. Same as I came in."),
                Goal("Clear the ward", Goal::At((10, 8))),
            ],
        },
        Beat {
            name: "",
            when: &[After("start", 25.0)],
            then: &[Order("Ward 1", Order::Hunt), Order("Ward 2", Order::Hunt)],
        },
        Beat {
            name: "clear",
            when: &[After("start", 0.0), Down("Ward 1"), Down("Ward 2")],
            then: &[
                Order(VENN, Order::Go(&[(10, 10), (10, 3), (11, 1)], 0.7)),
                Order(SAYE, Order::Go(&[(10, 10), (11, 3), (16, 2)], 0.6)),
                Goal("Get Venn to the switchboard", Goal::At((10, 2))),
            ],
        },
        Beat {
            name: "steps",
            when: &[After("clear", 0.0), In(((8, 4), (13, 7)))],
            then: &[
                Say(VALE, "There's a step here somewhere."),
                Say(VENN, "There are six. I live here."),
            ],
        },
        Beat {
            name: "board",
            when: &[After("clear", 0.0), Arrived(VENN), In(GALLERY)],
            then: &[
                Say(VENN, "One ward at a time. Keep them off the gallery."),
                Goal("Hold the gallery", Goal::Nowhere),
                Checkpoint,
            ],
        },
        // Each bank of switches takes whoever is left of a group out of it.
        Beat {
            name: "",
            when: &[After("board", 3.0)],
            then: &[Enter("Two 1", Order::Hunt), Enter("Two 2", Order::Hunt)],
        },
        Beat {
            name: "bank two",
            when: &[After("board", 18.0)],
            then: &[
                SoundOf(VENN, "switch"),
                Side("Two 1", Side::Friend),
                Side("Two 2", Side::Friend),
                Order("Two 1", OUTSIDE),
                Order("Two 2", OUTSIDE),
                Say(VENN, "Ward two is home."),
            ],
        },
        Beat {
            name: "",
            when: &[After("bank two", 3.0)],
            then: &[Enter("Five 1", Order::Hunt), Enter("Five 2", Order::Hunt)],
        },
        Beat {
            name: "bank five",
            when: &[After("bank two", 20.0)],
            then: &[
                SoundOf(VENN, "switch"),
                Side("Five 1", Side::Friend),
                Side("Five 2", Side::Friend),
                Order("Five 1", OUTSIDE),
                Order("Five 2", OUTSIDE),
                Say(VENN, "Ward five. That's your company, Corporal."),
            ],
        },
        Beat {
            name: "",
            when: &[After("bank five", 3.0)],
            then: &[Enter("Eight 1", Order::Hunt), Enter("Eight 2", Order::Hunt)],
        },
        Beat {
            name: "bank eight",
            when: &[After("bank five", 20.0)],
            then: &[
                SoundOf(VENN, "switch"),
                Side("Eight 1", Side::Friend),
                Side("Eight 2", Side::Friend),
                Order("Eight 1", OUTSIDE),
                Order("Eight 2", OUTSIDE),
                Say(VENN, "Ward eight. That's everyone I can reach."),
            ],
        },
        // The reserve moves under its own power, so no switch stops it.
        Beat {
            name: "reserve",
            when: &[After("bank eight", 2.0), Quiet, In(GALLERY)],
            then: &[
                Shut(STEPS),
                Order(SAYE, Order::Go(&[(7, 3)], 0.8)),
                Say(
                    VENN,
                    "The last squad isn't on my board. They're Rusk's own.",
                ),
                Goal("Draw them up the stairs", Goal::At((6, 1))),
                Checkpoint,
            ],
        },
        Beat {
            name: "",
            when: &[After("reserve", 1.0), Quiet],
            then: &[Call(
                SAYE,
                "Draw them up the stairs. I'll get the fire doors.",
            )],
        },
        Beat {
            name: "at the bottom",
            when: &[After("reserve", 4.0)],
            then: &[
                Enter("Reserve 1", Order::Guard((7, 8))),
                Enter("Reserve 2", Order::Guard((9, 9))),
                Enter("Reserve 3", Order::Guard((12, 8))),
            ],
        },
        Beat {
            name: "bait",
            when: &[After("at the bottom", 3.0), In(((5, 1), (7, 2)))],
            then: &[
                Order("Reserve 1", Order::Storm(UPSTAIRS)),
                Order("Reserve 2", Order::Storm(UPSTAIRS)),
                Order("Reserve 3", Order::Storm(UPSTAIRS)),
            ],
        },
        Beat {
            name: "trap",
            when: &[
                After("bait", 0.0),
                In(GALLERY),
                Any(&[There("Reserve 1", STAIRWELL), Down("Reserve 1")]),
                Any(&[There("Reserve 2", STAIRWELL), Down("Reserve 2")]),
                Any(&[There("Reserve 3", STAIRWELL), Down("Reserve 3")]),
            ],
            then: &[
                Shut(FIRE_DOORS),
                Order("Reserve 1", Order::Wait),
                Order("Reserve 2", Order::Wait),
                Order("Reserve 3", Order::Wait),
                Goal("", Goal::Nowhere),
                Checkpoint,
            ],
        },
        Beat {
            name: "locked in",
            when: &[After("trap", 1.5)],
            then: &[Say(SAYE, "Doors are shut. Both of them.")],
        },
        Beat {
            name: "noon",
            when: &[After("locked in", 2.0), Quiet],
            then: &[
                Sound("tram", None),
                Say(
                    CLERK,
                    "River gates to the exchange. The first tram is across.",
                ),
                Say(VENN, "Third Company is clear for release."),
                Lower,
            ],
        },
        // No hurry. The player decides when.
        Beat {
            name: "discharge",
            when: &[After("noon", 1.0), Quiet],
            then: &[Control("Return control", EVERYWHERE)],
        },
        Beat {
            name: "released",
            when: &[After("discharge", 0.0), Pressed],
            then: &[Release((13, 2))],
        },
        Beat {
            name: "",
            when: &[After("released", 3.0)],
            then: &[Sound("tram", None)],
        },
        Beat {
            name: "",
            when: &[After("released", 2.0)],
            then: &[Sound("heart", None)],
        },
        Beat {
            name: "",
            when: &[After("released", 3.1)],
            then: &[Sound("heart", None)],
        },
        Beat {
            name: "",
            when: &[After("released", 4.2)],
            then: &[Sound("heart", None)],
        },
        Beat {
            name: "",
            when: &[After("released", 5.3)],
            then: &[Sound("heart", None)],
        },
        Beat {
            name: "last word",
            when: &[After("released", 6.0)],
            then: &[Say(VALE, "Doc? You've still got my radio.")],
        },
        Beat {
            name: "",
            when: &[After("last word", 5.0)],
            then: &[Win],
        },
        Beat {
            name: "",
            when: &[Down(VENN)],
            then: &[Fail("Venn is dead")],
        },
        Beat {
            name: "",
            when: &[Down(SAYE)],
            then: &[Fail("Saye is dead")],
        },
    ],
};
