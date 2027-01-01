//! A way over the map: where the sound is as the piece goes by, as a finger drew it.

use std::fmt;
use std::str::FromStr;

use crate::map::{Landmark, Place, sounds};
use crate::mapping::Mapping;
use crate::moods::MOODS;
use crate::params::Params;

/// Parts of a whole that numbers are written in: finer than a finger, and short.
const PARTS: f64 = 1000.0;

/// Stops a path can have. A finger's is made of far fewer.
const MOST: usize = 200;

/// Somewhere the path goes through, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stop {
    /// How far into the piece, 0..1, counted in rounds of its first part.
    when: f64,
    place: Place,
}

/// Stops with straight lines between: never none, ascending by when.
#[derive(Clone, Debug, PartialEq)]
pub struct Path(Vec<Stop>);

impl Path {
    /// The place it is at, `when` of the way through the piece. It waits at both ends.
    pub fn at(&self, when: f64) -> Place {
        let after = self.0.partition_point(|stop| stop.when <= when);
        let last = self.0.len() - 1;
        let (from, to) = (self.0[after.saturating_sub(1)], self.0[after.min(last)]);
        let over = to.when - from.when;
        let share = if over > 0.0 {
            ((when - from.when) / over).clamp(0.0, 1.0)
        } else {
            0.0
        };
        [0, 1].map(|i| from.place[i] + (to.place[i] - from.place[i]) * share)
    }

    /// How far it goes on the whole, in widths of the map.
    pub fn length(&self) -> f64 {
        self.gone(1.0)
    }

    /// How far it has gone by then.
    pub fn gone(&self, when: f64) -> f64 {
        let legs = self.0.windows(2).take_while(|leg| leg[0].when < when);
        legs.map(|leg| {
            let here = if leg[1].when <= when {
                leg[1].place
            } else {
                self.at(when)
            };
            apart(leg[0].place, here)
        })
        .sum()
    }

    /// When it first has gone so far.
    pub fn when(&self, far: f64) -> f64 {
        let mut left = far;
        for leg in self.0.windows(2) {
            let long = apart(leg[0].place, leg[1].place);
            if left <= long && long > 0.0 {
                return leg[0].when + (leg[1].when - leg[0].when) * left / long;
            }
            left -= long;
        }
        self.0[self.0.len() - 1].when
    }

    /// How a part sounds so far through, whose own settings are `own`: as it did under the
    /// finger, with those settings a landmark among the moods.
    pub fn along<'a>(
        &'a self,
        mappings: &'a [Mapping],
        own: &'a Params,
    ) -> impl Fn(f64) -> Params + 'a {
        let landmarks: Vec<Landmark> = MOODS
            .iter()
            .map(|mood| (mood.mappings, mood.params()))
            .chain([(mappings, *own)])
            .map(|(mappings, params)| Landmark {
                mappings: mappings.to_vec(),
                params,
            })
            .collect();
        let sound = sounds(mappings, &landmarks);
        move |when| {
            sound(self.at(when))
                .into_iter()
                .fold(*own, |params, (knob, value)| {
                    params.with(knob, value as f32)
                })
        }
    }
}

/// How far it is from one place to another.
fn apart(from: Place, to: Place) -> f64 {
    (to[0] - from[0]).hypot(to[1] - from[1])
}

impl FromStr for Path {
    type Err = String;

    /// `0.500.400_1000.610.430`: when, how bright and how lively, in thousandths.
    fn from_str(written: &str) -> Result<Self, String> {
        let stop = |stop: &str| -> Option<Stop> {
            let number = |n: &str| n.parse::<u16>().ok().map(|n| f64::from(n) / PARTS);
            let numbers: Vec<f64> = stop.split('.').map(number).collect::<Option<_>>()?;
            match numbers[..] {
                [when, right, up] if numbers.iter().all(|n| *n <= 1.0) => Some(Stop {
                    when,
                    place: [right, up],
                }),
                _ => None,
            }
        };
        let stops: Option<Vec<Stop>> = written.split('_').map(stop).collect();
        match stops {
            Some(stops) if stops.len() <= MOST && stops.is_sorted_by_key(|stop| stop.when) => {
                Ok(Self(stops))
            }
            _ => Err(format!("no path over the map: {written}")),
        }
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, Stop { when, place }) in self.0.iter().enumerate() {
            let [when, right, up] = [*when, place[0], place[1]].map(|n| (n * PARTS).round());
            let between = if i == 0 { "" } else { "_" };
            write!(f, "{between}{when}.{right}.{up}")?;
        }
        Ok(())
    }
}
