/* ===============================================================================
Simulation of the evolution of the animal world.
Mechanism of evolution for the world.
03 Mar 2021.
----------------------------------------------------------------------------
Licensed under the terms of the GPL version 3.
http://www.gnu.org/licenses/gpl-3.0.html
Copyright (c) 2013-2023 by Artem Khomenko _mag12@yahoo.com.
=============================================================================== */

use std::ops::RangeInclusive;
use std::sync::{Arc, PoisonError, RwLock};
use std::sync::atomic::Ordering;
use rand::SeedableRng;
use rand::distr::{Distribution, Uniform};
use rand::rngs::SmallRng;
use rayon::prelude::*;

use crate::dot::{ElementsSheets, ElementsSheet};
use crate::geom::{Coord, Size};
use crate::environment::Environment;
use crate::organism::AnimalsSheet;
use crate::reactions::Reactions;

// Organisms are shared with the UI thread: the calculation locks them for writing for a turn,
// the UI locks them for reading for a frame.
pub type SharedAnimals = Arc<RwLock<AnimalsSheet>>;

pub struct Evolution {

   // Solar energy and elements, shared with the UI thread without locks
   pub elements: Arc<ElementsSheets>,

   // Organisms at points of the world
   pub animals: SharedAnimals,

   // Kind of organisms
   reactions: Reactions,
}

impl Evolution {

   #[must_use]
   pub fn new(elements: ElementsSheets, animals: AnimalsSheet, reactions: Reactions) -> Self {
      Self {
         elements: Arc::new(elements),
         animals: Arc::new(RwLock::new(animals)),
         reactions,
      }
   }


   pub fn make_tick(&mut self, env: &Environment, tick: usize) {
      // Process inanimal
      self.elements.get()
      .par_iter()
      .for_each(|sheet| {
         // Irradiate with solar energy or shuffle elements
         if sheet.volatility < 0.0 {
            Self::shine(env, sheet, tick);
         } else {
            Self::diffusion(env, sheet);
         }
      });

      // Process animal, the UI waits or shows the previous frame
      let mut animals = self.animals.write().unwrap_or_else(PoisonError::into_inner);

      // At least LUCA should always to be first at 0,0
      animals.implantation(&env.luca, tick);

      // NEW CODE
      // Here, at the first stage, we must calculate the change in the state of the finite state machines.
      // For every point on the ground parallel, each alive organism at the point.

      // Получаем доступ к программе организма:

      // 1. Текущая строка
      // 2. Набор строк программы, представляющих собой маску (требуемых включенных и выключенных сенсоров), действие в случае успеха и номер следующей строки при успехе или при неудаче.
      // 3. Также должны быть определены значения сенсоров:
      //    - либо сразу собирать всю информацию об окружении
      //    - либо по мере необходимости запрашивать информацию у окружающего мира
      //    - комбинированный вариант - запрашиваем и кешируем. После реализации станет ясно, есть ли выигрыш от кеша
      // 4. Сохраняем в организме результат выполнения действия, который может быть:
      //    - неудача, меняем номер текущей строки на номер для неудачи
      //    - успех, требуемое действие и номер строки для успеха и для неудачи
      // 5. Далее без распараллеливания, если успех, то пытаемся выполнить действие и потом меняем номер текущей строки на номер для успеха или неудачи

      // Что такое сенсор - это ген?

      // Behavior - old code
      Self::transfer(&mut animals, env);
      Self::escape(&mut animals);
      Self::attack(&mut animals);
      Self::catch(&mut animals);
      Self::cheese(&mut animals);
      Self::walk(&mut animals);

      // Digestion, reproduction and end of turn. While the stages above are empty and these three
      // touch only their own point, they are done in one pass over the memory instead of three.
      Self::live(&mut animals, &self.elements, &self.reactions, tick);
   }

   fn diffusion(env: &Environment, sheet: &ElementsSheet) {
      let mut rng = Self::fast_rng();
      let rnd_bit = Uniform::try_from(0..env.bits_count).unwrap();
      let rnd_dir = Uniform::try_from(0..8).unwrap();

      // Without bounds checking in the loop, all indexes are less than the number of bits
      let matrix = &sheet.matrix[..env.bits_count];
      let volatility = sheet.volatility;

      (0..env.num_points_to_diffuse).for_each(|_| {
         // Get a random point
         let origin_index = rnd_bit.sample(&mut rng);
         let origin_amount = matrix[origin_index].load(Ordering::Relaxed);

         // Amount to tranfer based on its volatility
         let share_amount = (origin_amount as f32 * volatility) as usize;

         // If there is something to transfer
         if share_amount > 0 {
            // Point to transfer amount (toroidal wraparound)
            let dir = rnd_dir.sample(&mut rng);
            let dest_index = Self::neighbour(env, origin_index, dir);

            // Add to destination and save, how much it turned out
            let old_val = matrix[dest_index].load(Ordering::Relaxed);
            let new_val = old_val.saturating_add(share_amount);
            matrix[dest_index].store(new_val, Ordering::Relaxed);
            let actual_share = new_val - old_val;

            // Deduct actual amount from origin
            matrix[origin_index].store(origin_amount - actual_share, Ordering::Relaxed);
         }
      });
   }


   // Fast generator for the model, seeded from the thread generator
   fn fast_rng() -> SmallRng {
      SmallRng::from_rng(&mut rand::rng())
   }


   // Serial number of the neighbouring bit in the direction (toroidal wraparound)
   fn neighbour(env: &Environment, origin: usize, dir: usize) -> usize {
      let count = env.bits_count as isize;
      let dest = origin as isize + env.distance(dir.into());

      // The distance is less than the number of bits, except for degenerate worlds
      if dest < 0 {
         (dest + count).rem_euclid(count) as usize
      } else if dest >= count {
         (dest - count).rem_euclid(count) as usize
      } else {
         dest as usize
      }
   }


   fn transfer(animals: &mut AnimalsSheet, env: &Environment) {
      // Pairs of points are prepared in small batches to load their stacks into the cache
      // all at once, instead of waiting for the memory at each random point in turn.
      const BATCH: usize = 16;

      let mut rng = Self::fast_rng();
      let rnd_bit = Uniform::try_from(0..env.bits_count).unwrap();
      let rnd_dir = Uniform::try_from(0..8).unwrap();

      let mut pairs = [(0, 0); BATCH];
      let mut remaining = env.num_points_to_diffuse;

      while remaining > 0 {
         let pairs = &mut pairs[..remaining.min(BATCH)];
         remaining -= pairs.len();

         for pair in pairs.iter_mut() {
            // Get a random source point
            let origin_bit = rnd_bit.sample(&mut rng);

            // Get destination point as source plus direction
            let dir = rnd_dir.sample(&mut rng);
            let dest_bit = Self::neighbour(env, origin_bit, dir);

            animals.touch(origin_bit, dest_bit);
            *pair = (origin_bit, dest_bit);
         }

         for &(origin_bit, dest_bit) in pairs.iter() {
            animals.transfer(origin_bit, dest_bit);
         }
      }
   }


   fn escape(_animals: &mut AnimalsSheet) {
      // At this stage there are no predators
   }


   fn live(animals: &mut AnimalsSheet, elements: &ElementsSheets, reactions: &Reactions, now: usize) {
      // Each point on the ground. Only this thread changes the elements at its point.
      animals.sheet
      .par_iter_mut()
      .enumerate()
      .for_each(|(serial, stack)| {
         // Each alive organism at the point
         stack.live(elements, serial, reactions, now);
      });
   }


   fn attack(_animals: &mut AnimalsSheet) {
      // At this stage there are no predators
   }


   fn catch(_animals: &mut AnimalsSheet) {
      // At this stage there are no predators
   }


   fn cheese(_animals: &mut AnimalsSheet) {
      // At this stage there are no muscle
   }


   fn walk(_animals: &mut AnimalsSheet) {
      // At this stage there are no walk
   }


   fn shine(env: &Environment, sheet: &ElementsSheet, tick: usize) {

      // Inspired by itertools::iproduct!
      type I = RangeInclusive<isize>;
      struct SquareIter {
         a: I,
         a_cur: Option<isize>,
         b: I,
         b_orig: I,
         anchor: Coord,
         size: Size,
         radius: isize,
      }

      impl SquareIter {
         fn new(radius: isize, anchor: Coord, size: Size) -> Self {
            let mut range = -radius..=radius;
            Self {
               a_cur: range.next(),
               a: range.clone(),
               b: range.clone(),
               b_orig: range,
               anchor,
               size,
               radius,
            }
         }
      }

      impl Iterator for SquareIter
      {
         type Item = (usize, usize);

         fn next(&mut self) -> Option<Self::Item> {

            // Evaluate second coordinate
            let j = match self.b.next() {
               None => {
                     // Start again
                     self.b = self.b_orig.clone();
                     {
                         let j = self.b.next()?;
                        self.a_cur = self.a.next(); // on next row
                        j
                     }
               }
               Some(j) => j
            };

            // From index position to horizontal coordinate with correction of the border
            let mut y = j + self.anchor.y as isize;
            if y < 0 {y += self.size.y as isize}
            else if y >= self.size.y as isize {y -= self.size.y as isize}

            match self.a_cur {
               None => None,
               Some(i) => {
                  // Distance from the anchor
                  let d = ((i * i + j * j) as f64).sqrt() + 1.0; // +1 to avoid artefacts with remaining brightness at the border of the radius

                  // Brightness is inversely proportional to distance
                  let b = if d < self.radius as f64 {
                     ((self.radius as f64 - d) / (self.radius as f64) * 100.0).round()
                  } else {0.0};

                  // From index position to horizontal coordinate with correction of the border
                  let mut x = i + self.anchor.x as isize;
                  if x < 0 {x += self.size.x as isize}
                  else if x >= self.size.x as isize {x -= self.size.x as isize}

                  // Transform x, y to serial number and return brightness
                  let serial = y * self.size.x as isize + x;
                  Some((serial as usize, b as usize))
               }
            }
         }
      }

      let r = env.light_radius as isize;

      // Sun radiation for time of day
      let sun_pos = env.sun_position(tick);
      let sun_area = SquareIter::new(r, sun_pos, env.world_size);
      for bit in sun_area {
         sheet.set(bit.0, bit.1);
      }
   }
}



#[cfg(test)]
mod tests {
   use super::*;
   use crate::reactions::Reaction;

   // A long run of a small crowded world: the counters of the stacks must match their content
   #[test]
   fn counters_survive_evolution() {
      let size = Size::new(12, 6);
      let reactions = (0..2)
      .map(|_| Reaction { vitality: 12, left: vec![], right: vec![] })
      .collect::<Reactions>();
      let env = Environment::new(size, 0.5, 0, reactions.len(), iced::Color::WHITE);

      let elements = [-1.0, 0.1].into_iter()
      .map(|volatility| ElementsSheet::new(size, 1000, volatility))
      .collect::<ElementsSheets>();
      let total = |elements: &ElementsSheets| (0..size.max_serial()).map(|serial| elements.amount(1, serial)).sum::<usize>();
      let initial = total(&elements);

      let animals = AnimalsSheet::new(size.max_serial(), 4);
      let mut evolution = Evolution::new(elements, animals, reactions);

      for tick in 0..3000 {
         evolution.make_tick(&env, tick);
         for stack in &evolution.animals.read().unwrap().sheet {
            stack.assert_counters();
         }
      }

      // The world is populated and diffusion does not lose elements
      let crowded = evolution.animals.read().unwrap().sheet.iter().filter(|stack| stack.is_full()).count();
      assert!(crowded > size.max_serial() / 2, "crowded points: {crowded}");
      assert_eq!(total(&evolution.elements), initial);
   }
}
