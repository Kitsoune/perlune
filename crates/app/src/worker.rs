use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use egui::Context;
use image::RgbaImage;
use perlune_core::bead::Bead;
use perlune_core::convert::{Conversion, ConversionError, Recipe, Style, convert};
use perlune_core::photo::{Adjustments, Photo};
use perlune_core::weave::Grid;

pub struct Job {
    pub photo: Arc<Photo>,
    pub adjustments: Adjustments,
    pub conversion: Option<ConversionJob>,
}

pub struct ConversionJob {
    pub grid: Grid,
    pub beads: Arc<Vec<Bead>>,
    pub recipes: Vec<Recipe>,
}

pub enum Outcome {
    Developed(Arc<RgbaImage>),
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

fn work(queue: &Receiver<(u64, Job)>, results: &Sender<(u64, Outcome)>, ctx: &Context) {
    let mut developed: Option<(Arc<Photo>, Adjustments, Arc<RgbaImage>)> = None;
    while let Ok(first) = queue.recv() {
        let (ticket, job) = queue.try_iter().last().unwrap_or(first);
        let publish = |outcome| {
            let delivered = results.send((ticket, outcome)).is_ok();
            ctx.request_repaint();
            delivered
        };
        let image = match &developed {
            Some((photo, adjustments, image))
                if Arc::ptr_eq(photo, &job.photo) && *adjustments == job.adjustments =>
            {
                Arc::clone(image)
            }
            _ => Arc::new(job.photo.develop(&job.adjustments)),
        };
        developed = Some((job.photo, job.adjustments, Arc::clone(&image)));
        if !publish(Outcome::Developed(Arc::clone(&image))) {
            return;
        }
        if let Some(conversion) = job.conversion {
            for recipe in conversion.recipes {
                let result = convert(&image, conversion.grid, &conversion.beads, &recipe);
                publish(Outcome::Converted(recipe.style, result));
            }
        }
        publish(Outcome::Finished);
    }
}
