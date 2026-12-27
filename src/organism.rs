/* ===============================================================================
Simulation of the evolution of the animal world.
Organism.
22 Apr 2021.
----------------------------------------------------------------------------
Licensed under the terms of the GPL version 3.
http://www.gnu.org/licenses/gpl-3.0.html
Copyright (c) 2013-2022 by Artem Khomenko _mag12@yahoo.com.
=============================================================================== */

use std::{cmp::max, fmt};
use rand::prelude::ThreadRng;
use serde::{Serialize, Deserialize};

use crate::genes::{Digestion, Reproduction, Gene, NutritionMode};
use crate::reactions::Reactions;
use crate::dot::ElementsSheets;
use crate::state::FSM;


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Organism {
   pub vitality: usize,
   pub birthday: usize,
   gene_digestion: Digestion,
   metabolism: usize,
   gene_reproduction: Reproduction,
   fcm: FSM,
}

impl Organism {
   #[must_use]
   pub fn new(vitality: usize, birthday: usize, gene_digestion: Digestion, gene_reproduction: Reproduction, fcm: FSM) -> Self {
      Self {
         vitality,
         birthday,
         metabolism: 0,
         gene_digestion,
         gene_reproduction,
         fcm,
      }
   }


   #[must_use]
   pub fn alive(&self, ) -> bool {
      self.vitality > 0
   }


   pub fn digestion_autotroph(&mut self, elements: &ElementsSheets, serial: usize, reactions: &Reactions) {
      // Check the availability of resources for digestion
      let r = self.gene_digestion.reaction;
      let r = reactions.get(r);
      let avail = r.left.iter().all(|reagent| {
            reagent.amount <= elements.amount(reagent.index, serial)
         });
      if !avail {
         return
      }

      // Process the reaction

      // Subtract source elements
      r.left.iter()
      .for_each(|reagent| {
         elements.get()[reagent.index].dec_amount(serial, reagent.amount);
      });

      // Add the resulting elements
      r.right.iter()
      .for_each(|reagent| {
         elements.get()[reagent.index].inc_amount(serial, reagent.amount);
      });

      // Increase vitality
      self.vitality = self.vitality.saturating_add(r.vitality);
   }


   pub fn digestion_heterotroph(&mut self, food: &Organism, reactions: &Reactions) {
      // For first part of portion
      let r = self.gene_digestion.reaction;
      let r = reactions.get(r);

      let portion = r.vitality + food.gene_reproduction.level / 2;
      
      // Increase vitality
      self.vitality = self.vitality.saturating_add(portion);
   }


   pub fn reproduction(&mut self, rng: &mut ThreadRng) -> Option<Organism> {
      // Check avaliability
      let level = self.gene_reproduction.level;
      if self.vitality > level {
         // Reducing own reserves of vitality
         self.vitality -= level;

         // Bring into the world a new organism
         let res = Self {
            vitality: level / 2,
            birthday: 0,
            metabolism: 0,
            gene_digestion: self.gene_digestion.mutate(rng),
            gene_reproduction: self.gene_reproduction.mutate(rng),
            fcm: self.fcm.clone(),
         };
         Some(res)

      } else {
         None
      }
   }


   #[must_use]
   pub fn reaction_index(&self) -> usize {
      self.gene_digestion.reaction
   }

   
   #[must_use]
   pub fn nutrition_mode(&self) -> NutritionMode {
      self.gene_digestion.mode
   }
}


impl fmt::Display for Organism {
   fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
       write!(f, "{}˄ {}Δ", self.vitality, self.gene_reproduction.level)
   }
}


// Organisms at one point
#[derive(Serialize, Deserialize)]
#[serde(from = "RawAnimalsStack")]
pub struct AnimalsStack {
   stack: Vec<Option<Organism>>,

   // Counters to skip a point without touching its slots, are not stored in the file
   #[serde(skip)]
   occupied: u32, // number of slots with organisms, alive or dead
   #[serde(skip)]
   alive: u32, // number of alive organisms
   #[serde(skip)]
   top: u32, // all the slots from this one are empty
}


// Stored part of the stack, the counters are restored on load
#[derive(Deserialize)]
struct RawAnimalsStack {
   stack: Vec<Option<Organism>>,
}


impl From<RawAnimalsStack> for AnimalsStack {
   fn from(raw: RawAnimalsStack) -> Self {
      let occupied = raw.stack.iter().flatten().count() as u32;
      let alive = raw.stack.iter().flatten().filter(|o| o.alive()).count() as u32;
      let top = raw.stack.iter().rposition(Option::is_some).map_or(0, |last| last as u32 + 1);

      Self {
         stack: raw.stack,
         occupied,
         alive,
         top,
      }
   }
}


impl<'s> AnimalsStack {

   #[must_use]
   pub fn new(max_animal_stack: usize) -> Self {
      Self{
         stack: vec![None; max_animal_stack],
         occupied: 0,
         alive: 0,
         top: 0,
      }
   }

   // Puts the organism into the first free slot, returns false if there is no room
   #[allow(dead_code)]
   pub fn put(&mut self, organism: Organism) -> bool {
      match self.get_slot_index(false) {
         Some(free_slot) => {
            self.place(free_slot, organism);
            true
         }
         None => false,
      }
   }


   // Stores the organism into the free slot and keeps the counters
   fn place(&mut self, free_slot: usize, organism: Organism) {
      debug_assert!(self.stack[free_slot].is_none());
      self.occupied += 1;
      self.alive += u32::from(organism.alive());
      self.top = self.top.max(free_slot as u32 + 1);
      self.stack[free_slot] = Some(organism);
   }


   // Extracts the organism from the slot and keeps the counters
   fn extract(&mut self, slot: usize) -> Option<Organism> {
      let organism = self.stack[slot].take();
      if let Some(organism) = &organism {
         self.occupied -= 1;
         self.alive -= u32::from(organism.alive());

         // Lower the border of occupied slots
         while self.top > 0 && self.stack[self.top as usize - 1].is_none() {
            self.top -= 1;
         }
      }
      organism
   }


   // True if there is at least one alive organism at the point
   #[must_use]
   pub fn has_alive(&self) -> bool {
      self.alive > 0
   }


   // True if there is nobody at the point, neither alive nor dead
   #[must_use]
   pub fn is_empty(&self) -> bool {
      self.occupied == 0
   }


   // True if there is no room for one more organism
   #[must_use]
   pub fn is_full(&self) -> bool {
      self.occupied as usize == self.stack.len()
   }


   // Organisms at the point, alive and dead, from the bottom of the stack
   pub fn organisms(&self) -> impl Iterator<Item = &Organism> {
      self.used().iter().flatten()
   }


   // Slots that can contain organisms, the rest are empty and there is no need to read them
   fn used(&self) -> &[Option<Organism>] {
      &self.stack[..self.top as usize]
   }


   // Returns iterator over alive organism in stack, if such exists
   fn get_mut_alive(&'s mut self) -> impl Iterator<Item = &'s mut Organism> {
      self.stack[..self.top as usize]
      .iter_mut()
      .filter_map(|item| item.as_mut().and_then(|o| o.alive().then_some(o)))
   }


   // Return index of first empty or occuped item
   #[must_use]
   pub fn get_slot_index(&self, occuped: bool) -> Option<usize> {
      // Without looking into the slots when the answer is known from the counter
      if occuped && self.is_empty() || !occuped && self.is_full() {
         return None;
      }

      let slot = self.used()
      .iter()
      .position(|opt| opt.is_some() == occuped);

      // If there are no holes, the first free slot is right above the occupied ones
      if occuped { slot } else { slot.or(Some(self.top as usize)) }
   }


   pub fn reproduction(&mut self, now: usize) {
      // Checking for free space at the point
      let free_slot = self.get_slot_index(false);
      if let Some(free_slot) = free_slot {

         // For optimization
         let mut rng = rand::rng();

         // Looking for among all living organisms at a point capable of reproducing. The first gets priority
         let opt_new_born = self
         .get_mut_alive()
         .find_map(|animal| animal.reproduction(&mut rng));

         // Ask about birth
         if let Some(mut new_born) = opt_new_born {
            // Place new organism
            new_born.birthday = now;
            self.place(free_slot, new_born);
         }
      }
   }


   pub fn end_of_turn(&mut self, now: usize) {
      let mut alive = 0;

      // Each alive organism at the point
      self.get_mut_alive()
      .for_each(|animal| {
         // Decrease vitality on methabolism
         animal.vitality = animal.vitality.saturating_sub(max(1, animal.metabolism));

         // In case of death keep the age
         if animal.vitality == 0 {
            animal.birthday = now - animal.birthday + 1;
         } else {
            alive += 1;
         }
      });

      self.alive = alive;
   }


   pub fn digestion(&mut self, elements: &ElementsSheets, serial: usize, reactions: &Reactions) {
      // Each alive organism at the point
      // The border may go down when the food is eaten
      let mut index = 0;
      while index < self.top as usize {
         let current = index;
         index += 1;

         let mode = match &self.stack[current] {
            Some(animal) if animal.alive() => animal.gene_digestion.mode,
            _ => continue,
         };

         match mode {
            NutritionMode::Autotroph => {
               if let Some(animal) = &mut self.stack[current] {
                  animal.digestion_autotroph(elements, serial, reactions);
               }
            }
            NutritionMode::Heterotroph => {
               // The first non-living organism at the point becomes food, leaving an empty slot
               let dead = self.used().iter()
               .position(|opt| opt.as_ref().is_some_and(|o| !o.alive()));

               if let Some(food) = dead.and_then(|dead| self.extract(dead))
                  && let Some(animal) = &mut self.stack[current] {
                     animal.digestion_heterotroph(&food, reactions);
                  }
            }
         }
      }
   }


   // The whole turn of the organisms at the point. All these stages touch only their own point,
   // so they are done in one pass while the stack is in the processor cache.
   pub fn live(&mut self, elements: &ElementsSheets, serial: usize, reactions: &Reactions, now: usize) {
      // Nothing happens without alive organisms
      if self.has_alive() {
         self.digestion(elements, serial, reactions);
         self.reproduction(now);
         self.end_of_turn(now);
      }
   }
}


#[derive(Serialize, Deserialize)]
// Keeps live and death organisms in the grid
pub struct AnimalsSheet {
   pub sheet: Vec<AnimalsStack>
}


impl fmt::Debug for AnimalsSheet {
   fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
      // Without content, it is too large
      f.debug_struct("AnimalsSheet").field("len", &self.sheet.len()).finish()
   }
}


impl AnimalsSheet {
   #[must_use]
   pub fn new(max_serial: usize, max_animal_stack: usize) -> Self {
      let mut sheet = Vec::with_capacity(max_serial);

      // Fill points with stacks for futures animals
      (0..max_serial)
      .for_each(|_| sheet.push(AnimalsStack::new(max_animal_stack)));

      Self {
         sheet,
      }
   }


   // Return stack of organisms at point
   #[must_use]
   pub fn get(&self, index: usize) -> &AnimalsStack {
      &self.sheet[index]
   }


   pub fn get_mut(&mut self, index: usize) -> &mut AnimalsStack {
      &mut self.sheet[index]
   }


   // Try to transfer organism between points
   pub fn transfer(&mut self, origin: usize, dest: usize) {

      // If there is something to transfer and free space at destinaton
      if let Some(source_index) = self.get(origin).get_slot_index(true)
         && let Some(dest_index) = self.get(dest).get_slot_index(false)
         // Extract organism from previous place
         && let Some(organism) = self.get_mut(origin).extract(source_index) {

            // And put it to the new place
            self.get_mut(dest).place(dest_index, organism);
         }
   }


   // Hint before transfer: reads the slots that it will most likely need, so the processor
   // loads them into the cache in advance. Does not change anything.
   pub fn touch(&self, origin: usize, dest: usize) {
      let origin = self.get(origin);
      if !origin.is_empty() {
         let dest = self.get(dest);
         if !dest.is_full() {
            // The first organism is usually at the bottom, the free slot is above the occupied ones
            std::hint::black_box(origin.stack[0].is_some());
            std::hint::black_box(dest.stack[dest.occupied as usize].is_some());
         }
      }
   }


   pub fn implantation(&mut self, luca: &Organism, now: usize) {
      let stack = self.get_mut(0);
      let first_alive = stack.get_mut_alive().next();
      if first_alive.is_none() {

         // Check free place
         if let Some(free_slot) = stack.get_slot_index(false) {
            let mut luca = luca.to_owned();
            luca.birthday = now;
            stack.place(free_slot, luca);
         }
      }
   }
}


#[cfg(test)]
mod tests {
   use super::*;
   use crate::dot::{ElementsSheet, ElementsSheets};
   use crate::geom::Size;
   use crate::reactions::Reaction;

   fn organism(vitality: usize, level: usize, mode: NutritionMode) -> Organism {
      Organism::new(vitality, 0, Digestion::new(0, 1, mode), Reproduction::new(level), FSM { index: 0, lines: vec![] })
   }

   fn reactions() -> Reactions {
      std::iter::once(Reaction { vitality: 5, left: vec![], right: vec![] }).collect()
   }

   impl AnimalsStack {
      // The counters must always match the content of the slots
      pub(crate) fn assert_counters(&self) {
         let occupied = self.stack.iter().flatten().count();
         let alive = self.stack.iter().flatten().filter(|o| o.alive()).count();
         let top = self.stack.iter().rposition(Option::is_some).map_or(0, |last| last + 1);
         assert_eq!(self.occupied as usize, occupied, "occupied");
         assert_eq!(self.alive as usize, alive, "alive");
         assert_eq!(self.top as usize, top, "top");
      }
   }

   #[test]
   fn counters_follow_put_and_transfer() {
      let mut sheet = AnimalsSheet::new(2, 3);
      assert!(sheet.get(0).is_empty());

      assert!(sheet.get_mut(0).put(organism(10, 100, NutritionMode::Autotroph)));
      assert!(sheet.get_mut(0).put(organism(0, 100, NutritionMode::Autotroph)));
      assert!(sheet.get_mut(0).put(organism(10, 100, NutritionMode::Autotroph)));
      assert!(!sheet.get_mut(0).put(organism(10, 100, NutritionMode::Autotroph)), "no room");
      assert!(sheet.get(0).is_full());
      sheet.get(0).assert_counters();

      // The first organism leaves a hole at the bottom, which is the first free slot
      sheet.transfer(0, 1);
      sheet.get(0).assert_counters();
      sheet.get(1).assert_counters();
      assert_eq!(sheet.get(0).get_slot_index(false), Some(0));
      assert_eq!(sheet.get(0).get_slot_index(true), Some(1));
      assert_eq!(sheet.get(1).get_slot_index(false), Some(1));

      // Then the dead one and the last alive
      sheet.transfer(0, 1);
      sheet.transfer(0, 1);
      sheet.transfer(0, 1); // nothing to transfer
      sheet.get(0).assert_counters();
      sheet.get(1).assert_counters();
      assert!(sheet.get(0).is_empty() && !sheet.get(0).has_alive());
      assert!(sheet.get(1).is_full() && sheet.get(1).has_alive());

      // Nothing happens when the destination is full
      sheet.transfer(1, 1);
      sheet.get(1).assert_counters();
   }

   #[test]
   fn heterotroph_eats_dead_and_death_is_counted() {
      let elements = std::iter::once(ElementsSheet::new(Size::new(1, 1), 0, 0.1)).collect::<ElementsSheets>();
      let reactions = reactions();

      let mut stack = AnimalsStack::new(4);
      stack.put(organism(1, 100, NutritionMode::Heterotroph));
      stack.put(organism(0, 40, NutritionMode::Autotroph));
      stack.put(organism(0, 60, NutritionMode::Autotroph));

      // One dead is eaten per turn: reaction vitality + half of food level - metabolism
      stack.live(&elements, 0, &reactions, 7);
      stack.assert_counters();
      assert_eq!(stack.occupied, 2);
      assert_eq!(stack.stack[0].as_ref().unwrap().vitality, 1 + 5 + 20 - 1);

      stack.live(&elements, 0, &reactions, 8);
      stack.assert_counters();
      assert_eq!(stack.occupied, 1);
      assert_eq!(stack.stack[0].as_ref().unwrap().vitality, 25 + 5 + 30 - 1);

      // Starvation
      for now in 9..9 + 59 {
         stack.live(&elements, 0, &reactions, now);
         stack.assert_counters();
      }
      assert!(!stack.has_alive());
      assert_eq!(stack.occupied, 1);
      assert_eq!(stack.stack[0].as_ref().unwrap().birthday, 9 + 58 + 1, "age at death");
   }

   #[test]
   fn reproduction_fills_first_free_slot() {
      let elements = std::iter::once(ElementsSheet::new(Size::new(1, 1), 0, 0.1)).collect::<ElementsSheets>();
      let reactions = reactions();

      let mut stack = AnimalsStack::new(2);
      stack.put(organism(1000, 100, NutritionMode::Autotroph));
      stack.live(&elements, 0, &reactions, 3);
      stack.assert_counters();
      assert!(stack.is_full());
      assert_eq!(stack.stack[1].as_ref().unwrap().birthday, 3);

      // No room for the next one
      stack.live(&elements, 0, &reactions, 4);
      stack.assert_counters();
      assert_eq!(stack.occupied, 2);
   }

   #[test]
   fn file_format_is_only_slots() {
      let mut stack = AnimalsStack::new(4);
      stack.put(organism(10, 100, NutritionMode::Autotroph));
      stack.put(organism(0, 100, NutritionMode::Heterotroph));
      stack.put(organism(10, 100, NutritionMode::Heterotroph));
      stack.extract(0);

      // The counters are not stored, the bytes are the same as for the plain vector of slots
      let bytes = bincode::serialize(&stack).unwrap();
      assert_eq!(bytes, bincode::serialize(&stack.stack).unwrap());

      // And the genes are stored without auxiliary data: reaction, number of reactions, mode and level
      let gene = Digestion::new(2, 5, NutritionMode::Heterotroph);
      assert_eq!(bincode::serialize(&gene).unwrap(), bincode::serialize(&(2usize, 5usize, NutritionMode::Heterotroph)).unwrap());
      assert_eq!(bincode::serialize(&Reproduction::new(9)).unwrap(), bincode::serialize(&9usize).unwrap());

      // The counters are restored on load
      let loaded: AnimalsStack = bincode::deserialize(&bytes).unwrap();
      loaded.assert_counters();
      assert_eq!((loaded.occupied, loaded.alive, loaded.top), (2, 1, 3));
   }
}
