//! Trade, by the rules of The Age of Kings (read from its executable; the
//! numbers are listed in `docs/aok-rules.md`, the unknowns in `U-TRADE-*`).
//!
//! The Market sells and buys food, wood and stone for gold in lots of 100.
//! A player has its own prices. Each purchase raises a price by 0.03 and each
//! sale lowers it by 0.03; when the purchases and sales of a resource balance
//! out the price returns to where it started. A purchase costs
//! `100 × price × (1 + fee)` gold (at least 25), a sale pays
//! `100 × price × (1 − fee)`. Tribute adds its fee on top of what is sent.
//! Trade carts and cogs shuttle between two of their buildings and are paid
//! for the distance.

use oar_core::Fixed;
use oar_data::ResourceKind;

use crate::combat::contact;
use crate::command::Rejection;
use crate::{PlayerId, Sim, Task, UnitId};

/// Resources in a lot at the Market.
pub const LOT: u32 = 100;

/// What the Market sells, in the executable's order: food, wood, stone.
pub const TRADED: [ResourceKind; 3] = [ResourceKind::Food, ResourceKind::Wood, ResourceKind::Stone];

/// A price's change by one trade.
fn step() -> Fixed {
    Fixed::from_ratio(3, 100)
}

/// A price at the start, and where it returns to.
fn base(i: usize) -> Fixed {
    if i == 2 {
        Fixed::from_ratio(13, 10)
    } else {
        Fixed::ONE
    }
}

/// The least a purchase costs, in gold.
const MIN_COST: i32 = 25;

/// One player's prices and what has been bought minus sold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Market {
    pub prices: [Fixed; 3],
    pub net: [i32; 3],
}

impl Market {
    pub fn new() -> Market {
        Market {
            prices: [base(0), base(1), base(2)],
            net: [0; 3],
        }
    }

    /// Whether any trade has moved a price.
    pub fn moved(&self) -> bool {
        self.net != [0; 3]
    }
}

impl Default for Market {
    fn default() -> Self {
        Market::new()
    }
}

/// A fixed-point value cut to a whole number.
fn whole(v: Fixed) -> i32 {
    i32::try_from(v.raw() >> Fixed::FRAC_BITS).unwrap_or(i32::MAX)
}

impl Sim {
    /// Whether `player` has a finished Market.
    fn has_market(&self, player: PlayerId) -> bool {
        self.units
            .iter()
            .any(|u| u.owner == Some(player) && u.is_complete() && self.type_of(u).market)
    }

    /// Applies a buy (`buy`) or sell command of `kind`.
    pub(crate) fn order_trade_goods(&mut self, player: PlayerId, kind: ResourceKind, buy: bool) {
        let Some(i) = TRADED.iter().position(|&k| k == kind) else {
            self.reject(player, Rejection::CannotTradeGoods);
            return;
        };
        if !self.has_market(player) {
            self.reject(player, Rejection::CannotTradeGoods);
            return;
        }
        let p = usize::from(player.0);
        let price = self.players[p].market.prices[i];
        let fee = self.slot(player, 78);
        let lot = Fixed::from_int(LOT as i32);
        let gold = ResourceKind::Gold.index();
        let (goods, net) = (kind.index(), if buy { 1 } else { -1 });
        if buy {
            let cost =
                whole(lot * price * (Fixed::ONE + fee) + Fixed::from_ratio(1, 2)).max(MIN_COST);
            if self.stockpiles[p][gold] < cost as u32 {
                self.reject(player, Rejection::CannotAfford);
                return;
            }
            self.stockpiles[p][gold] -= cost as u32;
            self.stockpiles[p][goods] += LOT;
        } else {
            if self.stockpiles[p][goods] < LOT {
                self.reject(player, Rejection::CannotAfford);
                return;
            }
            let pay = whole(lot * price * (Fixed::ONE - fee) + Fixed::from_ratio(1, 2)).max(0);
            self.stockpiles[p][goods] -= LOT;
            self.stockpiles[p][gold] += pay as u32;
        }
        let m = &mut self.players[p].market;
        m.net[i] += net;
        m.prices[i] = if m.net[i] == 0 {
            base(i)
        } else if buy {
            // Stand-in, see U-TRADE-3 in `docs/de-unknowns.md`: no limits are known.
            m.prices[i] + step()
        } else {
            (m.prices[i] - step()).max(Fixed::from_ratio(1, 100))
        };
    }

    /// Applies a tribute command: `amount` of `kind` to player `to`, plus a
    /// fee the sender pays on top (slot 46, the tribute inefficiency).
    pub(crate) fn order_tribute(
        &mut self,
        player: PlayerId,
        to: PlayerId,
        kind: ResourceKind,
        amount: u32,
    ) {
        let n = self.players.len();
        if to == player || usize::from(to.0) >= n || self.defeated[usize::from(to.0)] || amount == 0
        {
            self.reject(player, Rejection::CannotTribute);
            return;
        }
        let fee_rate = self.slot(player, 46);
        let have = self.stockpiles[usize::from(player.0)][kind.index()];
        let fee_of = |a: u32| {
            u32::try_from(whole(
                Fixed::from_int(a as i32) * fee_rate + Fixed::from_ratio(1, 2),
            ))
            .unwrap_or(0)
        };
        // Stand-in, see U-TRADE-4 in `docs/de-unknowns.md`: a sender with too
        // little sends what is left after the fee.
        let (sent, fee) = if have >= amount + fee_of(amount) {
            (amount, fee_of(amount))
        } else {
            let sent = u32::try_from(whole(
                Fixed::from_int(have as i32) * (Fixed::ONE - fee_rate),
            ))
            .unwrap_or(0);
            (sent, have - sent)
        };
        if sent == 0 {
            self.reject(player, Rejection::CannotAfford);
            return;
        }
        self.stockpiles[usize::from(player.0)][kind.index()] -= sent + fee;
        self.stockpiles[usize::from(to.0)][kind.index()] += sent;
    }

    /// Applies a trade command: the carts shuttle between the nearest of
    /// their own buildings and `market`.
    pub(crate) fn order_trade(&mut self, player: PlayerId, units: &[UnitId], market: UnitId) {
        let Some(m) = self.owned(player, market) else {
            return;
        };
        for &id in units {
            let Some(i) = self.owned(player, id) else {
                continue;
            };
            let between = self
                .type_of(&self.units[i])
                .trader
                .as_ref()
                .map(|t| t.between.clone());
            let fits = between.as_deref() == Some(self.type_of(&self.units[m]).name.as_str())
                && self.units[m].is_complete();
            if !fits {
                self.reject(player, Rejection::CannotTrade(id));
                continue;
            }
            if self.units[i]
                .trade_home
                .is_none_or(|h| h == market || self.index_of(h).is_none())
            {
                // The nearest other building of that kind becomes its home.
                let here = self.units[i].pos;
                let home = self
                    .units
                    .iter()
                    .filter(|u| {
                        u.id != market
                            && u.owner == Some(player)
                            && u.is_complete()
                            && Some(self.type_of(u).name.as_str()) == between.as_deref()
                    })
                    .min_by_key(|u| ((u.pos - here).length().raw(), u.id))
                    .map(|u| u.id);
                if home.is_none() {
                    self.reject(player, Rejection::CannotTrade(id));
                    continue;
                }
                self.units[i].trade_home = home;
            }
            self.units[i].task = Task::Trade { target: market };
            self.units[i].path.clear();
        }
    }

    /// One tick of trader `i` walking to `target`, being paid there.
    pub(crate) fn trade_tick(&mut self, i: usize, target: UnitId) {
        let Some(owner) = self.units[i].owner else {
            return self.idle(i);
        };
        let Some(j) = self.index_of(target) else {
            return self.idle(i);
        };
        if self.gap(i, j) > contact() {
            self.approach(i, j);
            return;
        }
        self.units[i].path.clear();
        let Some(home) = self.units[i].trade_home.and_then(|h| self.index_of(h)) else {
            return self.idle(i);
        };
        let Some(trader) = self.type_of(&self.units[i]).trader.clone() else {
            return self.idle(i);
        };
        let (from, to) = (self.units[home].pos, self.units[j].pos);
        // The distance between the buildings' edges (stand-in for how the
        // executable subtracts their sizes, see U-TRADE-1).
        let size = Fixed::from_int(i32::from(
            self.type_of(&self.units[j]).footprint.unwrap_or(0),
        ));
        let apart =
            |a: Fixed, b: Fixed| (if a > b { a - b } else { b - a } - size).max(Fixed::ZERO);
        let (dx, dy) = (apart(to.ne, from.ne), apart(to.se, from.se));
        let d = (dx * dx + dy * dy).sqrt().max(Fixed::from_ratio(1, 10));
        let width = Fixed::from_int(i32::from(self.map.width()));
        let profit = (d / width + Fixed::from_ratio(3, 10)) * trader.rate * d * Fixed::from_int(2)
            / trader.divisor;
        let gold = whole(profit + Fixed::from_ratio(1, 2)).max(0);
        self.stockpiles[usize::from(owner.0)][ResourceKind::Gold.index()] += gold as u32;
        // Back to where it came from, and on again.
        let came_from = self.units[home].id;
        self.units[i].trade_home = Some(target);
        self.units[i].task = Task::Trade { target: came_from };
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::{Fixed, Tile};
    use oar_data::{CivId, GameData, ResourceKind, TerrainId, Trader, UnitTypeId};

    use crate::command::{Command, CommandPayload, PlayerId, TICKS_PER_SECOND};
    use crate::map::Map;
    use crate::sim::{GameSetup, Sim, StartUnit};
    use crate::unit::UnitId;

    const P0: PlayerId = PlayerId(0);

    /// Player 0 has a Market (the sandbox's house), a second one and a cart
    /// (its villager); the fee is 30 % and a tribute's 20 %.
    fn game() -> Sim {
        let mut data = GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap();
        data.unit_types[8].market = true;
        data.unit_types[0].trader = Some(Trader {
            between: data.unit_types[8].name.clone(),
            rate: Fixed::from_ratio(23, 100),
            divisor: Fixed::ONE,
        });
        for civ in &mut data.civs {
            civ.slots.insert(78, Fixed::from_ratio(3, 10));
            civ.slots.insert(46, Fixed::from_ratio(1, 5));
        }
        let at = |t: u16, ne, se| StartUnit {
            owner: Some(P0),
            unit_type: UnitTypeId(t),
            pos: Tile::new(ne, se).center(),
        };
        Sim::new(
            Arc::new(data),
            &GameSetup {
                seed: 1,
                players: 2,
                resources: [1000; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(60, 60, TerrainId(0)),
                units: vec![at(8, 5, 5), at(8, 45, 5), at(0, 8, 8)],
            },
        )
        .unwrap()
    }

    fn send(sim: &mut Sim, payload: CommandPayload) {
        let tick = sim.tick();
        sim.step(&[Command {
            player: P0,
            tick,
            payload,
        }])
        .unwrap();
    }

    #[test]
    fn the_market_prices_move_by_trade_and_tribute_adds_its_fee() {
        let mut sim = game();
        // 100 food costs 100 × 1.0 × 1.3 = 130 gold; the price goes up by 0.03.
        send(
            &mut sim,
            CommandPayload::Buy {
                resource: ResourceKind::Food,
            },
        );
        assert_eq!(sim.stockpile(P0)[ResourceKind::Gold.index()], 870);
        assert_eq!(sim.stockpile(P0)[0], 1100);
        // Selling it again brings the price back to where it started.
        send(
            &mut sim,
            CommandPayload::Sell {
                resource: ResourceKind::Food,
            },
        );
        assert_eq!(sim.players[0].market.prices[0], Fixed::ONE);
        // Tribute of 100 wood costs 120 and the other player gets 100.
        send(
            &mut sim,
            CommandPayload::Tribute {
                to: PlayerId(1),
                resource: ResourceKind::Wood,
                amount: 100,
            },
        );
        assert_eq!(sim.stockpile(P0)[1], 880);
        assert_eq!(sim.stockpile(PlayerId(1))[1], 1100);
    }

    #[test]
    fn a_cart_is_paid_for_the_distance_between_its_markets() {
        let mut sim = game();
        let gold = ResourceKind::Gold.index();
        let before = sim.stockpile(P0)[gold];
        send(
            &mut sim,
            CommandPayload::Trade {
                units: vec![UnitId(2)],
                market: UnitId(1),
            },
        );
        for _ in 0..120 * TICKS_PER_SECOND {
            sim.step(&[]).unwrap();
            if sim.stockpile(P0)[gold] > before {
                break;
            }
        }
        // 40 tiles apart less the 3-tile market (the sandbox house is smaller),
        // on a map 60 wide: (d / 60 + 0.3) × 0.23 × d × 2, to the whole gold.
        let paid = sim.stockpile(P0)[gold] - before;
        assert!((15..=25).contains(&paid), "paid {paid}");
    }
}
