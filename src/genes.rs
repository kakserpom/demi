/* ===============================================================================
Simulation of the evolution of the animal world.
Genes.
22 Apr 2021.
----------------------------------------------------------------------------
Licensed under the terms of the GPL version 3.
http://www.gnu.org/licenses/gpl-3.0.html
Copyright (c) 2013-2022 by Artem Khomenko _mag12@yahoo.com.
=============================================================================== */

use rand::prelude::*;
use serde::{Serialize, Deserialize};

pub trait Gene {
   fn mutate(&self, rng: &mut ThreadRng) -> Self;
}


#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub enum NutritionMode {
   Autotroph,  // autotrophs (plants) - use light energy and elements to produce food
   Heterotroph,   // heterotrophs (animals) - eats autotrophs or other heterotrophs
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Digestion {
   pub reaction: usize, // reaction index
   number_of_reactions: usize,
   pub mode: NutritionMode,
}


impl Digestion {
   #[must_use]
   pub fn new(reaction: usize, number_of_reactions: usize, mode: NutritionMode) -> Self {
      assert!(number_of_reactions > 0, "Digestion::new() without reactions");

      Self {
         reaction,
         number_of_reactions,
         mode,
      }
   }
}

impl Gene for Digestion {
   fn mutate(&self, rng: &mut ThreadRng) -> Self {

      // Prepare a clone
      let mut res = self.clone();

      // Determine whether there will be a mutation, variability is number of reactions * 3
      let dice = rng.random_range(0..self.number_of_reactions * 3);

      // Change the reaction or the mode with equal probability
      if dice == self.reaction {
         res.mode = match self.mode {
            NutritionMode::Autotroph => NutritionMode::Heterotroph,
            NutritionMode::Heterotroph => NutritionMode::Autotroph,
         }
      } else if dice < self.number_of_reactions {
         res.reaction = dice;
      }

      res
   }
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reproduction {
   pub level: usize, // the level of strength (vitality) required to divide
}


impl Reproduction {
   #[must_use]
   pub fn new(level: usize) -> Self {
      Self {
         level,
      }
   }
}


impl Gene for Reproduction {
   fn mutate(&self, rng: &mut ThreadRng) -> Self {
      // Variability is 0..=2
      let level = match rng.random_range(0..=2) {
         0 => self.level.saturating_sub(1),
         1 => self.level.saturating_add(1),
         _ => self.level,
      };

      Self {
         level,
      }
   }
}
