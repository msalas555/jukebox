use anyhow::Result;
use rodio::{Decoder, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub fn generate_waveform(path: &Path, num_samples: usize) -> Result<Vec<f32>> {
    let file = File::open(path)?;
    let source = Decoder::new(BufReader::new(file))?;
    
    let samples: Vec<f32> = source
        .convert_samples::<f32>()
        .collect();
    
    if samples.is_empty() {
        return Ok(vec![0.0; num_samples]);
    }
    
    let total_samples = samples.len();
    let samples_per_bar = (total_samples as f64 / num_samples as f64).ceil() as usize;
    
    let mut peaks = Vec::with_capacity(num_samples);
    
    for i in 0..num_samples {
        let start = i * samples_per_bar;
        let end = std::cmp::min(start + samples_per_bar, total_samples);
        
        if start >= total_samples {
            peaks.push(0.0);
            continue;
        }
        
        let chunk = &samples[start..end];
        let rms = if !chunk.is_empty() {
            let sum: f32 = chunk.iter().map(|&s| s * s).sum();
            (sum / chunk.len() as f32).sqrt()
        } else {
            0.0
        };
        
        peaks.push(rms);
    }
    
    let max_peak = peaks.iter().cloned().fold(0.0_f32, f32::max);
    if max_peak > 0.0 {
        for peak in &mut peaks {
            *peak = (*peak / max_peak).min(1.0);
        }
    }
    
    Ok(peaks)
}