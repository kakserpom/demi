/* ===============================================================================
Simulation of the evolution of the animal world.
Piece of territory.
17 Feb 2021.
----------------------------------------------------------------------------
Licensed under the terms of the GPL version 3.
http://www.gnu.org/licenses/gpl-3.0.html
Copyright (c) 2013-2022 by Artem Khomenko _mag12@yahoo.com.
=============================================================================== */

use std::sync::atomic::{AtomicUsize, Ordering};
use iced::Color;
use serde::{Serialize, Deserialize};

use crate::geom::Size;

// Representation for display
#[derive(Debug, Clone, Copy)]
pub struct Dot {
   // Location
   pub x: usize,
   pub y: usize,

   // Color for display
   pub color: Color,
}

// Storage amount by points of one element.
// The amounts are atomic to share the sheet between the calculation threads and the UI thread
// without locks. With relaxed ordering it costs the same as an ordinary read and write.
#[derive(Serialize, Deserialize)]
pub struct ElementsSheet {
   pub matrix: Vec<AtomicUsize>,

   // How much the fraction moves during diffusion, from 0 to 1 for elements and <0 for energy
   pub volatility: f32,
}

impl ElementsSheet {
   #[must_use]
   pub fn new(size: Size, initial_amount: usize, volatility: f32) -> Self {

      // Amount of points
      let prod = size.x * size.y;

      Self {
         matrix: (0..prod).map(|_| AtomicUsize::new(initial_amount)).collect(),
         volatility,
      }
   }

   #[must_use]
   pub fn get(&self, i: usize) -> usize {
      self.matrix[i].load(Ordering::Relaxed)
   }

   pub fn set(&self, i: usize, amount: usize) {
      self.matrix[i].store(amount, Ordering::Relaxed);
   }

   // Increase the amount at the point by delta. The point should be changed by only one
   // thread at a time, otherwise one of the simultaneous changes may be lost.
   pub fn inc_amount(&self, i: usize, delta: usize) {
      let amount = &self.matrix[i];
      amount.store(amount.load(Ordering::Relaxed).saturating_add(delta), Ordering::Relaxed);
   }

   // Decrease the amount at the point by delta, with the same restriction
   pub fn dec_amount(&self, i: usize, delta: usize) {
      let amount = &self.matrix[i];
      amount.store(amount.load(Ordering::Relaxed).saturating_sub(delta), Ordering::Relaxed);
   }
}

#[derive(Serialize, Deserialize)]
pub struct ElementsSheets(Vec<ElementsSheet>);

impl ElementsSheets {
   #[must_use]
   pub fn get(&self) -> &[ElementsSheet] {
      &self.0
   }

   // Amount of the element at the point
   #[must_use]
   pub fn amount(&self, element_index: usize, serial: usize) -> usize {
      self.0[element_index].get(serial)
   }
}

impl std::fmt::Debug for ElementsSheets {
   fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
      // Without content, it is too large
      f.debug_struct("ElementsSheets").field("len", &self.0.len()).finish()
   }
}

impl std::iter::FromIterator<ElementsSheet> for ElementsSheets {
   fn from_iter<I: IntoIterator<Item = ElementsSheet>>(iter: I) -> Self {
      Self(iter.into_iter().collect())
   }
}
