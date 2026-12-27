// How a member of staff works, by the game's keys and codes, in the order the window shows them: the ratings of the
// Tactics tab, the formations he prefers, what he wants of set pieces, the traits of a human manager, and what he may
// tend to do. Their words are in `staffStyleText`; the codes are those of `staff_style.rs` and `tendencies.rs`.

/** The ratings, 1 to 20: the football he plays, how he runs a team, and how he runs a club. */
export const STYLE_RATINGS = {
  playing: [
    "attacking", "directness", "tempo", "width", "pressing", "depth", "offside", "marking", "sitting_back",
    "free_roles", "fluidity", "flexibility", "playmaker",
  ],
  running: [
    "squad_rotation", "substitutions", "buying_players", "hard_training", "mind_games", "coaching_technique",
  ],
  board: ["business", "resources", "patience", "interference"],
} as const;

/** The four formations he has with the ball; without it he has as many, under the same names with `_out` after them. */
export const FORMATION_PLACES = ["first", "second", "defensive", "attacking"] as const;

/** The game's names of the formations, the same in every language. */
export const FORMATIONS: Readonly<Record<number, string>> = {
  0x03: "4-4-2",
  0x04: "4-3-3 DM Wide",
  0x07: "4-4-2 Diamond Narrow",
  0x16: "4-4-2 2DM",
  0x1b: "4-3-2-1 DM AM Narrow",
  0x1c: "4-2-4 DM Wide",
  0x1d: "4-2-3-1 DM AM Wide",
  0x1e: "5-3-2 DM WB",
  0x20: "4-1-4-1 DM",
  0x21: "4-4-1-1 2DM",
  0x23: "5-2-3 DM Wide",
  0x3e: "4-2-2-2 DM AM Narrow",
  0x3f: "5-2-2-1 DM AM",
  0x40: "5-2-1-2 DM AM",
  0x41: "3-2-5 DM 2AM Wide",
  0x44: "5-2-3 DM Wide",
  0x45: "5-3-2 DM Narrow",
};

/** What he wants of set pieces, in the order the game keeps it. */
export const SET_PIECES = ["delivery", "posts", "target", "marking", "attackers", "defenders", "line"] as const;

/** What the game says of a human manager, 0 to 100. */
export const MANAGER_TRAITS = [
  "finances", "discipline", "loyalty", "consistency", "domestic_players", "hands_on", "media",
] as const;

/** The kinds of training a coach has stars for. */
export const TRAINING = [
  "attacking_tactical", "attacking_technical", "defending_tactical", "defending_technical", "possession_tactical",
  "possession_technical", "goalkeeping", "fitness", "set_pieces",
] as const;

/** What someone may tend to do, by the game's codes, in the groups the list to add one from has. */
export const TENDENCIES = {
  transfers: [1, 2, 3, 93, 4, 92, 24, 99, 97, 100, 59, 5, 64, 25, 67, 66, 58, 98, 60, 61],
  matches: [
    19, 17, 75, 20, 21, 80, 95, 82, 81, 89, 84, 85, 87, 90, 91, 77, 76, 78, 38, 79, 16, 15, 63, 65, 72, 73,
  ],
  club: [6, 57, 69, 96, 39, 40, 62, 22],
  board: [27, 34, 36, 31, 37, 33, 35, 94],
  touchline: [48, 49, 51, 50, 52, 53, 54, 55],
} as const;

/** The most someone tends to do something. */
export const MOST_TENDENCY = 20;

/** The game's own pages name what someone tends to do from the first on, and what he tends not to do below the second. */
export const TENDS_FROM = 15;
export const TENDS_NOT_BELOW = 6;

/** The most someone knows of a nation. */
export const MOST_KNOWLEDGE = 100;
