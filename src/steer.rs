//! Moving the title's own selection along its last row by pressing left or right for the player,
//! one title frame at a time and behind a cover: while PengTube's icon is selected the title's
//! selection waits on the row's first icon, where up from PengTube's icon lands.

use crate::nav::{LEFT, RIGHT};

/// Title frames a press is held, and frames from one press to the next.
const HOLD: u8 = 2;
const CYCLE: u8 = 4;
/// Title frames to wait after the presses for a read to show where the selection went, and how
/// many times to press again when it is not where it should be.
const SETTLE: u8 = 12;
const RETRIES: u8 = 2;

/// What to do on a title frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Press(u8),
    Release(u8),
    Wait,
    Done,
}

pub struct Steer {
    /// The pad or the keyboard: where the presses go.
    pub source: usize,
    target: u8,
    press: u8,
    left: u8,
    frame: u8,
    settle: u8,
    retries: u8,
}

impl Steer {
    /// Presses from `column` to `target` along the row; `None` when it is there already.
    pub fn toward(source: usize, column: u8, target: u8) -> Option<Self> {
        let mut steer = Steer {
            source,
            target,
            press: 0,
            left: 0,
            frame: 0,
            settle: 0,
            retries: RETRIES,
        };
        steer.aim(column).then_some(steer)
    }

    fn aim(&mut self, column: u8) -> bool {
        self.press = if column > self.target { LEFT } else { RIGHT };
        self.left = column.abs_diff(self.target);
        self.frame = 0;
        self.left > 0
    }

    /// One title frame; `column` is where the latest read shows the selection on the row.
    pub fn frame(&mut self, column: Option<u8>) -> Act {
        if self.left > 0 {
            let frame = self.frame;
            self.frame = (frame + 1) % CYCLE;
            return match frame {
                0 => Act::Press(self.press),
                HOLD => {
                    self.left -= 1;
                    if self.left == 0 {
                        self.settle = SETTLE;
                    }
                    Act::Release(self.press)
                }
                _ => Act::Wait,
            };
        }
        if self.settle > 0 {
            self.settle -= 1;
            return Act::Wait;
        }
        match column {
            Some(column) if self.retries > 0 && self.aim(column) => {
                self.retries -= 1;
                Act::Wait
            }
            _ => Act::Done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The acts until done, with the read showing `seen` once the presses are over.
    fn run(mut steer: Steer, seen: &[u8]) -> Vec<Act> {
        let mut acts = Vec::new();
        let mut reads = seen.iter();
        let mut column = None;
        loop {
            let act = steer.frame(column);
            if act == Act::Wait && steer.left == 0 && steer.settle == 0 {
                column = reads.next().copied();
            }
            if act == Act::Done {
                return acts;
            }
            if act != Act::Wait {
                acts.push(act);
            }
            assert!(acts.len() < 40, "steering ends");
        }
    }

    #[test]
    fn presses_go_one_frame_apart_toward_the_column_and_again_if_it_was_missed() {
        use Act::{Press, Release};
        let cases = [
            (
                "from the third to the first",
                (2, 0),
                vec![0],
                vec![Press(LEFT), Release(LEFT), Press(LEFT), Release(LEFT)],
            ),
            (
                "from the second to the last",
                (1, 3),
                vec![3],
                vec![Press(RIGHT), Release(RIGHT), Press(RIGHT), Release(RIGHT)],
            ),
            (
                "a missed press",
                (1, 0),
                vec![1, 0],
                vec![Press(LEFT), Release(LEFT), Press(LEFT), Release(LEFT)],
            ),
            (
                "a selection never seen to move",
                (1, 0),
                vec![1, 1, 1],
                vec![
                    Press(LEFT),
                    Release(LEFT),
                    Press(LEFT),
                    Release(LEFT),
                    Press(LEFT),
                    Release(LEFT),
                ],
            ),
        ];
        for (name, (from, to), seen, want) in cases {
            let steer = Steer::toward(0, from, to).expect(name);
            assert_eq!(run(steer, &seen), want, "{name}");
        }
        assert!(Steer::toward(0, 0, 0).is_none(), "already there");
    }

    #[test]
    fn a_press_is_held_for_whole_frames() {
        let mut steer = Steer::toward(0, 1, 0).unwrap();
        let acts: Vec<Act> = (0..CYCLE).map(|_| steer.frame(Some(1))).collect();
        assert_eq!(
            acts,
            [Act::Press(LEFT), Act::Wait, Act::Release(LEFT), Act::Wait]
        );
    }
}
