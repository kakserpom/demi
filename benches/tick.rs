/* ===============================================================================
Simulation of the evolution of the animal world.
Benchmarks for the hot paths: a tick of evolution and reading dots for display.
27 Dec 2026.
----------------------------------------------------------------------------
Licensed under the terms of the GPL version 3.
http://www.gnu.org/licenses/gpl-3.0.html
Copyright (c) 2013-2026 by Artem Khomenko <_mag12@yahoo.com>.
=============================================================================== */

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rayon::prelude::*;
use criterion::{black_box, criterion_group, criterion_main, Criterion};
use demi::dot::{ElementsSheet, ElementsSheets};
use demi::environment::Environment;
use demi::evolution::Evolution;
use demi::genes::{Digestion, NutritionMode, Reproduction};
use demi::organism::{AnimalsSheet, Organism};
use demi::project::Project;
use demi::state::FSM;
use demi::world::World;

// How the world is populated before measuring
#[derive(Clone, Copy)]
enum Population {
   Empty,  // only LUCA
   Sparse, // three organisms at every second point, nobody breeds
   Full,   // everybody breeds, all the stacks are filled after a few ticks
}

fn project() -> Project {
   // Default project from the root of the package
   Project::new(PathBuf::from("./demi.toml"))
}

fn organism(vitality: usize, level: usize, mode: NutritionMode, project: &Project) -> Organism {
   Organism::new(
      vitality,
      0,
      Digestion::new(project.luca_reaction, project.reactions.len(), mode),
      Reproduction::new(level),
      FSM { index: 0, lines: vec![] },
   )
}

fn evolution(population: Population) -> (Environment, Evolution) {
   let project = project();
   let size = project.size;

   let env = Environment::new(
      size,
      project.resolution,
      project.luca_reaction,
      project.reactions.len(),
      project.heterotroph_color,
   );

   let elements = project.elements.iter()
   .map(|v| ElementsSheet::new(size, v.init_amount, v.volatility))
   .collect::<ElementsSheets>();

   let mut animals = AnimalsSheet::new(size.max_serial(), project.max_animal_stack);

   // Enough to not die and to not overflow during the measurement
   let vitality = usize::MAX / 2;

   match population {
      Population::Empty => (),
      Population::Sparse => {
         let never = usize::MAX;
         for stack in animals.sheet.iter_mut().step_by(2) {
            stack.put(organism(vitality, never, NutritionMode::Autotroph, &project));
            stack.put(organism(vitality, never, NutritionMode::Heterotroph, &project));
            stack.put(organism(0, never, NutritionMode::Autotroph, &project));
         }
      }
      Population::Full => {
         for stack in &mut animals.sheet {
            stack.put(organism(vitality, 1000, NutritionMode::Autotroph, &project));
         }
      }
   }

   let mut evolution = Evolution::new(elements, animals, project.reactions);

   // Warm up to reach the steady state
   for tick in 0..20 {
      evolution.make_tick(&env, tick);
   }

   (env, evolution)
}

fn benchmark_make_tick(c: &mut Criterion) {
   let mut group = c.benchmark_group("make_tick");
   group.sample_size(30);
   group.measurement_time(Duration::from_secs(8));

   for (name, population) in [
      ("empty", Population::Empty),
      ("sparse", Population::Sparse),
      ("full", Population::Full),
   ] {
      let (env, mut evolution) = evolution(population);
      let mut tick = 20;

      group.bench_function(name, |b| {
         b.iter(|| {
            evolution.make_tick(&env, tick);
            tick += 1;
         });
      });
   }

   // The same with a reader that holds the organisms for a frame 60 times per second,
   // in parallel, like the UI when drawing the bitmap
   let (env, mut evolution) = evolution(Population::Sparse);
   let animals = Arc::clone(&evolution.animals);
   let stop = Arc::new(AtomicBool::new(false));
   let reader = std::thread::spawn({
      let stop = Arc::clone(&stop);
      move || {
         while !stop.load(Ordering::Relaxed) {
            {
               let animals = animals.read().unwrap();
               // As for the color of a dot, the first organism at each point is enough
               let count = animals.sheet.par_iter().filter(|stack| stack.organisms().next().is_some_and(Organism::alive)).count();
               black_box(count);
            }
            std::thread::sleep(Duration::from_millis(16));
         }
      }
   });

   let mut tick = 20;
   group.bench_function("sparse_while_drawing", |b| {
      b.iter(|| {
         evolution.make_tick(&env, tick);
         tick += 1;
      });
   });

   stop.store(true, Ordering::Relaxed);
   reader.join().unwrap();

   group.finish();
}

fn benchmark_world_dot(c: &mut Criterion) {
   let mut group = c.benchmark_group("world_dot");
   group.sample_size(30);

   // The calculation thread is paused after creation
   let world = World::new(project(), false);
   let size = world.size();

   // The whole world, as for the bitmap at the minimum scale
   group.bench_function("scan", |b| {
      b.iter(|| {
         let world = world.view();
         let mut acc = 0.0;
         for y in 0..size.y as isize {
            for x in 0..size.x as isize {
               acc += world.dot(x, y).color.a;
            }
         }
         black_box(acc)
      });
   });

   group.finish();
}

criterion_group!(benches, benchmark_make_tick, benchmark_world_dot);
criterion_main!(benches);
