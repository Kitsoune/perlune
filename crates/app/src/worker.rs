use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use egui::Context;
use image::RgbaImage;
use perlune_core::band::{Arrangement, compose};
use perlune_core::bead::{Bead, find_in_catalog};
use perlune_core::convert::{Conversion, ConversionError, Recipe, Style, convert};
use perlune_core::mask::Mask;
use perlune_core::photo::{Adjustments, Photo};
use perlune_core::weave::Grid;

pub struct Job {
    pub photo: Arc<Photo>,
    pub mask: Arc<Mask>,
    pub adjustments: Adjustments,
    pub beads: Arc<Vec<Bead>>,
    pub motifs: Vec<(Grid, Recipe)>,
    pub band: Option<BandPlan>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BandPlan {
    pub rows: usize,
    pub arrangement: Arrangement,
    pub background: Option<Bead>,
}

pub enum Outcome {
    Converted(Style, Result<Conversion, ConversionError>),
    Finished,
}

pub struct Worker {
    jobs: Sender<(u64, Job)>,
    outcomes: Receiver<(u64, Outcome)>,
    latest: u64,
    busy: bool,
}

impl Worker {
    pub fn new(ctx: Context) -> Self {
        let (jobs, queue) = channel();
        let (results, outcomes) = channel();
        thread::spawn(move || work(&queue, &results, &ctx));
        Self {
            jobs,
            outcomes,
            latest: 0,
            busy: false,
        }
    }

    pub fn submit(&mut self, job: Job) {
        self.latest += 1;
        self.busy = self.jobs.send((self.latest, job)).is_ok();
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }

    pub fn poll(&mut self) -> Vec<Outcome> {
        let mut fresh = Vec::new();
        while let Ok((ticket, outcome)) = self.outcomes.try_recv() {
            match outcome {
                Outcome::Finished if ticket == self.latest => self.busy = false,
                Outcome::Finished => {}
                outcome => fresh.push(outcome),
            }
        }
        fresh
    }
}

type Developed = (Arc<Photo>, Arc<Mask>, Adjustments, RgbaImage);

fn work(queue: &Receiver<(u64, Job)>, results: &Sender<(u64, Outcome)>, ctx: &Context) {
    let mut developed: Option<Developed> = None;
    while let Ok(first) = queue.recv() {
        let (ticket, job) = queue.try_iter().last().unwrap_or(first);
        let is_known = developed
            .as_ref()
            .is_some_and(|(photo, mask, adjustments, _)| {
                Arc::ptr_eq(photo, &job.photo)
                    && Arc::ptr_eq(mask, &job.mask)
                    && *adjustments == job.adjustments
            });
        if !is_known {
            let image = job.photo.develop(&job.adjustments, Some(&job.mask));
            developed = Some((
                Arc::clone(&job.photo),
                Arc::clone(&job.mask),
                job.adjustments,
                image,
            ));
        }
        let Some((.., image)) = &developed else {
            continue;
        };
        for (grid, recipe) in &job.motifs {
            let result = convert(image, *grid, &job.beads, recipe)
                .map(|conversion| woven_band(conversion, job.band.as_ref()));
            if results
                .send((ticket, Outcome::Converted(recipe.style, result)))
                .is_err()
            {
                return;
            }
            ctx.request_repaint();
        }
        if results.send((ticket, Outcome::Finished)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn woven_band(conversion: Conversion, plan: Option<&BandPlan>) -> Conversion {
    let Some(plan) = plan else {
        return conversion;
    };
    let white = || find_in_catalog("DB0200").cloned();
    let Some(background) = plan.background.clone().or_else(white) else {
        return conversion;
    };
    match compose(
        &conversion.pattern,
        plan.rows,
        plan.arrangement,
        &background,
    ) {
        Ok(pattern) => Conversion {
            pattern,
            ..conversion
        },
        Err(_) => conversion,
    }
}
