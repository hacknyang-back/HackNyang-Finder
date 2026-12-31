//! Apache-2.0. 0.1초마다 주파수 대역별 크기를 구하고 두 시간축을 맞춘다.
use crate::scan::Control;
use std::f32::consts::TAU;
const N: usize = 1024;
const B: usize = 96;
type Print = [f32; B];
fn spectrum(samples: &[i16], window: &[f32], twiddle: &[(f32, f32)]) -> Print {
    let mut z = [(0., 0.); N];
    for i in 0..N {
        z[i.reverse_bits() >> (usize::BITS - 10)] = (samples[i] as f32 * window[i], 0.);
    }
    let mut width = 2;
    while width <= N {
        let half = width / 2;
        for offset in (0..N).step_by(width) {
            for j in 0..half {
                let (x, y) = z[offset + j];
                let (u, v) = z[offset + j + half];
                let (s, c) = twiddle[j * N / width];
                let (a, b) = (u * c - v * s, u * s + v * c);
                z[offset + j] = (x + a, y + b);
                z[offset + j + half] = (x - a, y - b);
            }
        }
        width *= 2;
    }
    let mut bins = [0.; B];
    for (i, &(x, y)) in z.iter().enumerate().skip(5).take(B * 4) {
        bins[(i - 5) / 4] += x * x + y * y
    }
    let norm = bins.iter().sum::<f32>().sqrt();
    if norm < 12000. {
        return [0.; B];
    }
    for v in &mut bins {
        *v = v.sqrt() / norm;
    }
    bins
}
fn prints(pcm: &[i16], c: &Control) -> Result<Vec<Print>, String> {
    let w = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
        .collect::<Vec<_>>();
    let tw = (0..N / 2)
        .map(|i| (-TAU * i as f32 / N as f32).sin_cos())
        .collect::<Vec<_>>();
    let mut p = vec![];
    for i in 0..pcm.len() * 10 / super::RATE {
        if i % 50 == 0 && !c.tick(0) {
            return Err("취소".into());
        }
        p.push(spectrum(&pcm[i * super::RATE / 10..], &w, &tw));
    }
    Ok(p)
}
fn score(a: &Print, b: &Print) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>().min(1.)
}
pub fn compare(a: &[i16], b: &[i16], c: &Control) -> Result<super::Verdict, String> {
    let a = prints(a, c)?;
    let b = prints(b, c)?;
    let mut best = (0., 0, 0);
    let active = a
        .iter()
        .filter(|v| **v != [0.; B])
        .count()
        .min(b.iter().filter(|v| **v != [0.; B]).count());
    for lag in -20i32..=20 {
        if !c.tick(0) {
            return Err("취소".into());
        }
        let i = (-lag).max(0) as usize;
        let j = lag.max(0) as usize;
        let mut sum = 0.;
        let mut count = 0;
        for (x, y) in a.iter().skip(i).zip(b.iter().skip(j)) {
            if *x == [0.; B] && *y == [0.; B] {
                continue;
            }
            sum += score(x, y);
            count += 1;
        }

        let total = a.len().max(b.len());
        let overlap = a.len().saturating_sub(i).min(b.len().saturating_sub(j));
        let value = sum / (count + total - overlap).max(1) as f32;
        if value > best.0 {
            best = (value, i, j)
        }
    }
    let (sim, i, j) = best;
    if active < 30 || active * 3 <= a.len().max(b.len()) {
        return Ok(super::Verdict::plain("판단 보류 · 무음 또는 짧은 소리"));
    }
    let x = &a[i..];
    let y = &b[j..];
    let mut worst = (0., 0);
    let mut changes = 0;
    let mut bad = 0;
    let mut runs = 0;
    for (n, (v, w)) in x.iter().zip(y).enumerate() {
        if n > 0 && score(v, v) > 0. && score(&x[n - 1], v) < 0.85 {
            changes += 1;
        }
        if *v == [0.; B] && *w == [0.; B] {
            continue;
        }
        let diff = 1. - score(v, w);
        if diff > 0.32 {
            bad += 1;
            runs += 1
        } else {
            runs = 0
        }
        if diff > worst.0 {
            worst = (diff, n)
        }
        if runs >= 6 {
            bad += 3
        }
    }
    let label = if a.len().abs_diff(b.len()) > 20 || sim < 0.88 || bad * 20 > active {
        "다른 녹음·편집 가능성"
    } else if changes < 4 {
        "판단 보류 · 반복음"
    } else if sim >= 0.94 {
        "같은 녹음 후보 · 재인코딩 가능"
    } else {
        "판단 보류 · 일부 유사"
    };
    let t = worst.1;
    let detail = format!(
        "대역 유사도 {:.1}% · B 시차 {:+.1}초\r\n차이가 가장 큰 공통 구간\r\nA {:.1}~{:.1}초 / B {:.1}~{:.1}초\r\n길이 차이 {:.1}초 · 다른 구간이나 무음도 확인하세요.",
        sim * 100.,
        (j as f32 - i as f32) / 10.,
        (t + i) as f32 / 10.,
        (t + i + 1) as f32 / 10.,
        (t + j) as f32 / 10.,
        (t + j + 1) as f32 / 10.,
        a.len().abs_diff(b.len()) as f32 / 10.
    );
    Ok(super::Verdict {
        label,
        detail,
        start: [t.saturating_sub(20) + i, t.saturating_sub(20) + j],
    })
}
#[cfg(test)]
#[test]
fn insufficient_audio() {
    let s = vec![0; super::RATE * 4];
    assert!(
        compare(&s, &s, &Control::default())
            .unwrap()
            .label
            .contains("무음")
    );
    let s = (0..s.len())
        .map(|i| ((i as f32 * 0.25).sin() * 1024.) as i16)
        .collect::<Vec<_>>();
    assert!(
        compare(&s, &s, &Control::default())
            .unwrap()
            .label
            .contains("보류")
    );
}
#[test]
fn short_sound_then_silence() {
    let mut s = vec![0; super::RATE * 12];
    for (n, x) in s.iter_mut().take(4 * super::RATE - 100).enumerate() {
        *x = ((n as f32 * (0.05 + (n / 3000) as f32 * 0.05)).sin() * 1800.) as i16;
    }
    assert!(
        compare(&s, &s, &Control::default())
            .unwrap()
            .label
            .contains("무음")
    );
}
