//! Fitting a line drawn by hand with few smooth curves (G18.8): what the vector pencil makes of
//! its samples, so the layer it leaves has a handful of points to edit instead of one for every
//! sample.
//!
//! The samples are cut at their corners (where the hand turned sharply, within a few samples),
//! and each run between two corners is fitted with cubic curves by least squares, cut again where
//! a curve strays further than the tolerance from its samples (P. J. Schneider, "An Algorithm for
//! Automatically Fitting Digitized Curves", Graphics Gems, 1990). Curves that meet inside a run
//! share their tangent; a run that is straight within the tolerance is one straight line.
//!
//! A [`Fitter`] is fed sample by sample, so the line can be shown fitted while it is drawn: the
//! pieces far enough behind the pen are settled and never change again, and what the fitter
//! gives at the pen's release is what it showed, with only the last pieces still moving. The
//! same samples always give the same pieces. Everything here is pure and builds for the browser.

/// A point.
pub type P = [f64; 2];

/// The most samples a fitter takes (the rest of the stroke is left out).
pub const MAX_SAMPLES: usize = 200_000;
/// A turn of this angle or more (radians), made within a few samples, is a corner.
const CORNER: f64 = 50.0 * std::f64::consts::PI / 180.0;
/// A corner's turn over half the window is at least this part of its turn over the whole of it
/// (a curve turns half as much over half the way).
const SHARP: f64 = 0.7;
/// Samples far apart (a fast hand) say little about how sudden a turn was, and a hand slows down
/// at a corner: the further apart, the more of a turn a corner takes, up to this many times.
const SPARSE: f64 = 2.4;
/// How far a straight piece's end may lean from the way it has to keep (its cosine): not at all.
const LEAN: f64 = 0.999_999;

/// One piece of the fitted line: a cubic curve from `from` to `to` with the handles `c1` and
/// `c2`, or a straight line (`line`: the handles lie on it, a third along).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub from: P,
    pub c1: P,
    pub c2: P,
    pub to: P,
    pub line: bool,
    /// The sample it ends at (as the fitter counts those it kept).
    pub end: usize,
}

impl Piece {
    /// The point at `t` (0 at `from`, 1 at `to`).
    pub fn at(&self, t: f64) -> P {
        let s = 1.0 - t;
        let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        [a * self.from[0] + b * self.c1[0] + c * self.c2[0] + d * self.to[0], a * self.from[1] + b * self.c1[1] + c * self.c2[1] + d * self.to[1]]
    }

    /// Its first and second derivatives at `t`.
    fn slopes(&self, t: f64) -> (P, P) {
        let s = 1.0 - t;
        let (a, b, c) = (sub(self.c1, self.from), sub(self.c2, self.c1), sub(self.to, self.c2));
        let first = add(add(mul(a, 3.0 * s * s), mul(b, 6.0 * s * t)), mul(c, 3.0 * t * t));
        let second = add(mul(sub(b, a), 6.0 * s), mul(sub(c, b), 6.0 * t));
        (first, second)
    }
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn mul(a: P, k: f64) -> P {
    [a[0] * k, a[1] * k]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn neg(a: P) -> P {
    [-a[0], -a[1]]
}

fn far(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// `v` made one long; none when it has no length.
fn unit(v: P) -> Option<P> {
    let l = v[0].hypot(v[1]);
    (l.is_finite() && l > 1e-12).then(|| [v[0] / l, v[1] / l])
}

/// The `n` numbers (up to four) that `a` times them gives `b` for; none when `a` cannot tell them
/// apart.
fn solve(mut a: [[f64; 4]; 4], mut b: [f64; 4], n: usize) -> Option<[f64; 4]> {
    let n = n.min(4);
    let scale = (0..n).map(|i| a[i][i].abs()).fold(0.0, f64::max);
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    for col in 0..n {
        let pivot = (col..n).max_by(|x, y| a[*x][col].abs().total_cmp(&a[*y][col].abs()))?;
        if a[pivot][col].abs() <= scale * 1e-10 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let k = a[row][col] / a[col][col];
            for j in col..n {
                a[row][j] -= k * a[col][j];
            }
            b[row] -= k * b[col];
        }
    }
    let mut x = [0.0f64; 4];
    for row in (0..n).rev() {
        let mut v = b[row];
        for j in row + 1..n {
            v -= a[row][j] * x[j];
        }
        x[row] = v / a[row][row];
    }
    x.iter().take(n).all(|v| v.is_finite()).then_some(x)
}

/// Fits the samples of one stroke as they come.
#[derive(Clone, Debug)]
pub struct Fitter {
    tol: f64,
    pts: Vec<P>,
    /// How far along the samples each one is.
    along: Vec<f64>,
    /// The pieces that are settled.
    done: Vec<Piece>,
    /// Where the pieces still open begin, and the tangent they have to leave that sample with
    /// (none: a corner, or the stroke's start).
    start: usize,
    tan: Option<P>,
    /// How many samples there must be before the next look at what can be settled.
    check_at: usize,
}

impl Fitter {
    /// A fitter whose curves stay within `tolerance` of the samples (in the samples' own unit: a
    /// pencil gives about a screen pixel and a half, whatever the zoom).
    pub fn new(tolerance: f64) -> Fitter {
        let tol = if tolerance.is_finite() { tolerance.clamp(1e-6, 1e9) } else { 1.0 };
        Fitter { tol, pts: Vec::new(), along: Vec::new(), done: Vec::new(), start: 0, tan: None, check_at: 8 }
    }

    /// The pieces fitting `points`, all at once.
    pub fn of(points: &[P], tolerance: f64) -> Vec<Piece> {
        let mut f = Fitter::new(tolerance);
        for p in points {
            f.push(*p);
        }
        f.pieces()
    }

    /// How many samples it kept, and how long the line through them is.
    pub fn len(&self) -> usize {
        self.pts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pts.is_empty()
    }

    pub fn length(&self) -> f64 {
        self.along.last().copied().unwrap_or(0.0)
    }

    /// The next sample. One that is not a number, or lies on the one before it, is left out.
    pub fn push(&mut self, p: P) {
        if !(p[0].is_finite() && p[1].is_finite()) || p[0].abs() > 1e12 || p[1].abs() > 1e12 || self.pts.len() >= MAX_SAMPLES {
            return;
        }
        match (self.pts.last(), self.along.last()) {
            (Some(last), Some(so_far)) => {
                let d = far(*last, p);
                if d < 1e-9 {
                    return;
                }
                self.along.push(so_far + d);
            }
            _ => self.along.push(0.0),
        }
        self.pts.push(p);
        if self.pts.len() >= self.check_at {
            self.settle();
            // (the longer what is still open, the less often it is looked at: a long straight
            // line stays one piece and would be fitted whole each time)
            let open = self.pts.len().saturating_sub(self.start);
            self.check_at = self.pts.len() + (open / 8).max(4);
        }
    }

    /// The window a corner is looked for in, and the one a tangent is taken over.
    fn window(&self) -> f64 {
        self.tol * 4.0
    }

    /// The way the line goes at sample `i`, by the trend of samples `lo` to `hi` around it: the
    /// parabola nearest to them (least squares), so that neither one shaky sample nor the line's
    /// own bend throws it off. With fewer than three samples, the way from `lo` to `hi`.
    fn trend(&self, i: usize, lo: usize, hi: usize) -> Option<P> {
        let chord = unit(sub(self.pt(hi), self.pt(lo)));
        let scale = self.way(hi) - self.way(lo);
        if hi < lo + 2 || scale <= 0.0 {
            return chord;
        }
        // The sums of s^0 to s^4 and of the samples times s^0 to s^2, s being how far along from
        // `i` a sample is.
        let (mut m0, mut m1, mut m2, mut m3, mut m4) = (0.0, 0.0, 0.0, 0.0, 0.0);
        let (mut r0, mut r1, mut r2) = ([0.0, 0.0], [0.0, 0.0], [0.0, 0.0]);
        for j in lo..=hi {
            let s = (self.way(j) - self.way(i)) / scale;
            let p = sub(self.pt(j), self.pt(i));
            m0 += 1.0;
            m1 += s;
            m2 += s * s;
            m3 += s * s * s;
            m4 += s * s * s * s;
            r0 = add(r0, p);
            r1 = add(r1, mul(p, s));
            r2 = add(r2, mul(p, s * s));
        }
        // p = c + a s + b s^2: the three equations solved for a (Cramer's rule).
        let det = m0 * (m2 * m4 - m3 * m3) - m1 * (m1 * m4 - m3 * m2) + m2 * (m1 * m3 - m2 * m2);
        if !det.is_finite() || det.abs() < 1e-9 {
            return chord;
        }
        let a = |r0: f64, r1: f64, r2: f64| (m0 * (r1 * m4 - m3 * r2) - r0 * (m1 * m4 - m3 * m2) + m2 * (m1 * r2 - r1 * m2)) / det;
        unit([a(r0[0], r1[0], r2[0]), a(r0[1], r1[1], r2[1])]).or(chord)
    }

    fn pt(&self, i: usize) -> P {
        self.pts.get(i).copied().unwrap_or([0.0, 0.0])
    }

    fn way(&self, i: usize) -> f64 {
        self.along.get(i).copied().unwrap_or(0.0)
    }

    /// The sample at least `w` before `i` (no further back than `first`), and after it (no
    /// further than `last`).
    fn back(&self, first: usize, i: usize, w: f64) -> usize {
        let mut j = i;
        while j > first && self.way(i) - self.way(j) < w {
            j -= 1;
        }
        j
    }

    fn ahead(&self, last: usize, i: usize, w: f64) -> usize {
        let mut j = i;
        while j < last && self.way(j) - self.way(i) < w {
            j += 1;
        }
        j
    }

    /// The middle of samples `a` to `b` (either may come first).
    fn middle(&self, a: usize, b: usize) -> P {
        let (a, b) = (a.min(b), a.max(b));
        let mut sum = [0.0, 0.0];
        for j in a..=b {
            sum = add(sum, self.pt(j));
        }
        mul(sum, 1.0 / (b - a + 1) as f64)
    }

    /// How much the line turns at sample `i`, looking `w` back and ahead (no further than
    /// `last`), and how far it had to look. Each way is taken to the middle of the samples
    /// between half of `w` and all of it, so one shaky sample does not make a turn.
    fn turn(&self, last: usize, i: usize, w: f64) -> (f64, f64) {
        let (near_a, near_b) = (self.back(0, i, w * 0.5), self.ahead(last, i, w * 0.5));
        // (a sample much further off than `w` is not by this place: the nearer one alone then)
        let by = |far_one: usize, near: usize| if (self.way(i) - self.way(far_one)).abs() <= w * 1.5 { far_one } else { near };
        let (a, b) = (by(self.back(0, i, w), near_a), by(self.ahead(last, i, w), near_b));
        let (before, after) = (self.middle(a, near_a), self.middle(near_b, b));
        let span = (self.way(i) - self.way(a)).max(self.way(b) - self.way(i));
        match (unit(sub(self.pt(i), before)), unit(sub(after, self.pt(i)))) {
            (Some(u), Some(v)) => (dot(u, v).clamp(-1.0, 1.0).acos(), span),
            _ => (0.0, span),
        }
    }

    /// The corners between samples `first` and `last`: where the line turns sharply and at once.
    fn corners(&self, first: usize, last: usize) -> Vec<usize> {
        let w = self.window();
        let mut found: Vec<(usize, f64)> = Vec::new();
        for i in first + 1..last {
            if self.way(i) - self.way(first) < w * 0.5 || self.way(last) - self.way(i) < w * 0.5 {
                continue;
            }
            let (wide, span) = self.turn(last, i, w);
            if wide < CORNER * (span / (w * 1.5)).clamp(1.0, SPARSE) {
                continue;
            }
            let (near, _) = self.turn(last, i, w * 0.5);
            if near < wide * SHARP {
                continue;
            }
            // (of those close together, the sharpest; two turns three quarters of a window apart
            // are two corners: a line that goes out and comes back by another way)
            match found.last_mut() {
                Some((j, sharp)) if self.way(i) - self.way(*j) < w * 0.75 => {
                    if near > *sharp {
                        (*j, *sharp) = (i, near);
                    }
                }
                _ => found.push((i, near)),
            }
        }
        found.into_iter().map(|f| f.0).collect()
    }

    /// Settles what the pen is far enough from: the runs that end at a corner, and of a long
    /// smooth run all but its last two pieces.
    fn settle(&mut self) {
        let Some(last) = self.pts.len().checked_sub(1) else { return };
        let safe = self.way(last) - 2.0 * self.window();
        while let Some(c) = self.corners(self.start, last).into_iter().next() {
            if self.way(c) > safe {
                // (a corner too near the pen may still move: nothing past it is settled yet)
                return;
            }
            let mut run = self.run(self.start, c, self.tan, None, true);
            self.done.append(&mut run);
            (self.start, self.tan) = (c, None);
        }
        let pieces = self.run(self.start, last, self.tan, None, false);
        let Some(keep) = pieces.len().checked_sub(2).filter(|k| *k >= 1) else { return };
        let Some(joint) = pieces.get(keep - 1).copied() else { return };
        self.tan = if joint.line { unit(sub(joint.to, joint.from)) } else { unit(sub(joint.to, joint.c2)) };
        self.start = joint.end;
        self.done.extend(pieces.into_iter().take(keep));
    }

    /// The whole line as it is now: the settled pieces, and the open ones fitted to the pen.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut out = self.done.clone();
        let Some(last) = self.pts.len().checked_sub(1).filter(|l| *l > self.start) else { return out };
        let (mut from, mut tan) = (self.start, self.tan);
        for c in self.corners(self.start, last) {
            out.extend(self.run(from, c, tan, None, true));
            (from, tan) = (c, None);
        }
        out.extend(self.run(from, last, tan, None, true));
        out
    }

    /// The line as a closed shape: it ends where it began, smoothly unless it arrives there at an
    /// angle. Fitted anew from all the samples.
    pub fn closed(&self) -> Vec<Piece> {
        let Some(first) = self.pts.first().copied() else { return Vec::new() };
        let mut all = Fitter::new(self.tol);
        // (nothing is settled on the way: the first piece must know how the last one arrives)
        all.check_at = usize::MAX;
        for p in &self.pts {
            all.push(*p);
        }
        all.push(first);
        let Some(last) = all.pts.len().checked_sub(1).filter(|l| *l >= 2) else { return Vec::new() };
        if far(all.pt(last), first) > 0.0 {
            // (the first sample was too near the last to be kept: the last becomes it)
            if let Some(p) = all.pts.last_mut() {
                *p = first;
            }
        }
        let w = all.window();
        let leaves = unit(sub(all.pt(all.ahead(last, 0, w)), first));
        let arrives = unit(sub(first, all.pt(all.back(0, last, w))));
        let seam = match (leaves, arrives) {
            (Some(a), Some(b)) if dot(a, b) > CORNER.cos() => unit(add(a, b)),
            _ => None,
        };
        let mut out = Vec::new();
        let (mut from, mut tan) = (0, seam);
        for c in all.corners(0, last) {
            out.extend(all.run(from, c, tan, None, true));
            (from, tan) = (c, None);
        }
        out.extend(all.run(from, last, tan, seam.map(neg), true));
        out
    }

    /// How far `p` is from the line through `a` along `dir` (`long` from `a` to its end); far when
    /// it lies before the start or past the end.
    fn off(&self, a: P, dir: P, long: f64, p: P) -> f64 {
        let v = sub(p, a);
        let s = dot(v, dir);
        if s < -self.tol || s > long + self.tol {
            return f64::INFINITY;
        }
        (v[0] * dir[1] - v[1] * dir[0]).abs()
    }

    /// The way the line goes at sample `i` inside the run from `first` to `last`: the trend of the
    /// samples two windows to each side of it.
    fn joint(&self, first: usize, last: usize, i: usize) -> Option<P> {
        let w = self.window() * 2.0;
        let lo = self.back(first, i, w).min(i.saturating_sub(1)).max(first);
        let hi = self.ahead(last, i, w).max(i + 1).min(last);
        self.trend(i, lo, hi)
    }

    /// The pieces fitting samples `first` to `last`, a run with no corner inside. Each piece
    /// reaches as far as one curve can stay within the tolerance of the samples; the next begins
    /// there and leaves the way the line goes at that place. `tan1` is the way the run has to
    /// leave its first sample, `tan2` the way back from its last one (none: as fits best).
    /// `even`: a last piece much shorter than the one before shares the samples of the two with
    /// it (not for pieces settled as the pen goes: those do not wait for what comes later).
    fn run(&self, first: usize, last: usize, tan1: Option<P>, tan2: Option<P>, even: bool) -> Vec<Piece> {
        let mut out: Vec<Piece> = Vec::new();
        let (mut from, mut tan) = (first, tan1);
        // (each turn takes at least one sample)
        while from < last {
            if let Some(piece) = self.one(from, last, tan, tan2) {
                out.push(piece);
                break;
            }
            let to = self.reach(first, last, from, tan);
            let way = self.joint(first, last, to);
            let piece = self.one(from, to, tan, way.map(neg)).unwrap_or_else(|| self.bridge(from, to));
            tan = if piece.line { unit(sub(piece.to, piece.from)) } else { way };
            from = to;
            out.push(piece);
        }
        if even {
            self.evened(first, last, tan1, tan2, &mut out);
        }
        out
    }

    /// The furthest sample one piece from `from` reaches inside the run from `first` to `last`
    /// (which one piece does not cover whole): looked for in doubling steps, then between the
    /// last that was reached and the first that was not.
    fn reach(&self, first: usize, last: usize, from: usize, tan: Option<P>) -> usize {
        let fits = |to: usize| self.one(from, to, tan, self.joint(first, last, to).map(neg)).is_some();
        let (mut ok, mut bad, mut step) = (from + 1, last, 2usize);
        while from + step < last {
            if fits(from + step) {
                ok = from + step;
                step = step.saturating_mul(2);
            } else {
                bad = from + step;
                break;
            }
        }
        while bad > ok + 1 {
            let mid = ok + (bad - ok) / 2;
            if fits(mid) {
                ok = mid;
            } else {
                bad = mid;
            }
        }
        ok
    }

    /// When the last of `pieces` (a run from `first` to `last`, as [`Self::run`] made it) is much
    /// shorter than the one before it, the two are fitted anew to meet half way, where that fits.
    fn evened(&self, first: usize, last: usize, tan1: Option<P>, tan2: Option<P>, pieces: &mut Vec<Piece>) {
        let Some(n) = pieces.len().checked_sub(2) else { return };
        let before = n.checked_sub(1).and_then(|k| pieces.get(k)).copied();
        let (from, tan) = match before {
            Some(b) => (b.end, if b.line { unit(sub(b.to, b.from)) } else { unit(sub(b.to, b.c2)) }),
            None => (first, tan1),
        };
        let Some(mid) = pieces.get(n).map(|p| p.end) else { return };
        if (self.way(last) - self.way(mid)) * 3.0 >= self.way(mid) - self.way(from) {
            return;
        }
        let half = self.ahead(last, from, (self.way(last) - self.way(from)) / 2.0);
        if half <= from || half >= last {
            return;
        }
        let way = self.joint(first, last, half);
        if let (Some(a), Some(b)) = (self.one(from, half, tan, way.map(neg)), self.one(half, last, way, tan2))
            && !a.line
            && !b.line
        {
            pieces.truncate(n);
            pieces.push(a);
            pieces.push(b);
        }
    }

    /// The straight way from sample `f` to sample `l`, as a piece.
    fn bridge(&self, f: usize, l: usize) -> Piece {
        let (a, b) = (self.pt(f), self.pt(l));
        let third = mul(sub(b, a), 1.0 / 3.0);
        Piece { from: a, c1: add(a, third), c2: sub(b, third), to: b, line: true, end: l }
    }

    /// One piece through samples `f` to `l`, when one stays within the tolerance of them: a
    /// straight line where they are straight and no other way is asked of its ends, else a curve.
    fn one(&self, f: usize, l: usize, tan1: Option<P>, tan2: Option<P>) -> Option<Piece> {
        if l <= f {
            return None;
        }
        let (a, b) = (self.pt(f), self.pt(l));
        if let Some(dir) = unit(sub(b, a)) {
            let leans = |t: Option<P>, sign: f64| t.is_some_and(|t| dot(t, dir) * sign < LEAN);
            let long = far(a, b);
            if !leans(tan1, 1.0) && !leans(tan2, -1.0) && (f + 1..l).all(|i| self.off(a, dir, long, self.pt(i)) <= self.tol) {
                return Some(self.bridge(f, l));
            }
        }
        self.cubic(f, l, tan1, tan2)
    }

    /// One curve through samples `f` to `l` that stays within the tolerance of them. It leaves
    /// along `tan1` and arrives against `tan2`; an end with none is free: its handle is the one
    /// that fits the samples best.
    fn cubic(&self, f: usize, l: usize, tan1: Option<P>, tan2: Option<P>) -> Option<Piece> {
        let (p0, p3) = (self.pt(f), self.pt(l));
        let total = self.way(l) - self.way(f);
        let chord = unit(sub(p3, p0));
        // An end with too few samples by it to say where its handle goes leaves as they go.
        let few = l - f < 5;
        let guess1 = || self.trend(f, f, self.ahead(l, f, self.window() * 2.0).max(f + 2).min(l)).or(chord);
        let guess2 = || self.trend(l, self.back(f, l, self.window() * 2.0).min(l.saturating_sub(2)).max(f), l).map(neg).or(chord.map(neg));
        let (tan1, tan2) = (tan1.or_else(|| if few { guess1() } else { None }), tan2.or_else(|| if few { guess2() } else { None }));
        if l - f == 1 || total <= 0.0 {
            let d = far(p0, p3) / 3.0;
            let (t1, t2) = (tan1.or(chord).unwrap_or([1.0, 0.0]), tan2.or(chord.map(neg)).unwrap_or([-1.0, 0.0]));
            return Some(Piece { from: p0, c1: add(p0, mul(t1, d)), c2: add(p3, mul(t2, d)), to: p3, line: false, end: l });
        }
        // Each sample's place along the curve: at first, as far along as it is along the samples.
        let mut u: Vec<f64> = (f..=l).map(|i| (self.way(i) - self.way(f)) / total).collect();
        let within = self.tol * self.tol;
        for _ in 0..5 {
            let piece = match self.shape(f, l, &u, tan1, tan2) {
                Some(piece) => piece,
                // (a free end that cannot be told: as the samples by it go)
                None => self.shape(f, l, &u, tan1.or_else(guess1), tan2.or_else(guess2))?,
            };
            let (worst, _) = self.worst(f, l, &piece, &u);
            if worst <= within {
                return Some(piece);
            }
            // (too far off to be mended by moving the samples along the curve)
            if worst > within * 16.0 || !self.slide(f, &piece, &mut u) {
                break;
            }
        }
        None
    }

    /// The curve from sample `f` to sample `l` that is nearest to the samples at their places
    /// `u` (least squares): of those that leave along `tan1` and arrive against `tan2`, the
    /// lengths of the two handles; a free end's handle may be anywhere. None when a free end's
    /// handle cannot be told from the samples, or lands somewhere wild.
    fn shape(&self, f: usize, l: usize, u: &[f64], tan1: Option<P>, tan2: Option<P>) -> Option<Piece> {
        let (p0, p3) = (self.pt(f), self.pt(l));
        // What is not known: one number for a handle of a given way (its length), two for a free
        // one (where it is). Each sample says how much of each it sees.
        let mut a = [[0.0f64; 4]; 4];
        let mut b = [0.0f64; 4];
        let n = usize::from(tan1.is_none()) + usize::from(tan2.is_none()) + 2;
        for (k, t) in u.iter().enumerate() {
            let s = 1.0 - t;
            let (b0, b1, b2, b3) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
            let mut cols = [[0.0f64; 2]; 4];
            let mut rest = sub(self.pt(f + k), add(mul(p0, b0), mul(p3, b3)));
            let mut next = 0;
            match tan1 {
                Some(t1) => {
                    cols[next] = mul(t1, b1);
                    rest = sub(rest, mul(p0, b1));
                    next += 1;
                }
                None => {
                    cols[next] = [b1, 0.0];
                    cols[next + 1] = [0.0, b1];
                    next += 2;
                }
            }
            match tan2 {
                Some(t2) => {
                    cols[next] = mul(t2, b2);
                    rest = sub(rest, mul(p3, b2));
                }
                None => {
                    cols[next] = [b2, 0.0];
                    cols[next + 1] = [0.0, b2];
                }
            }
            for i in 0..n {
                for j in 0..n {
                    a[i][j] += dot(cols[i], cols[j]);
                }
                b[i] += dot(cols[i], rest);
            }
        }
        let long = far(p0, p3);
        let total = self.way(l) - self.way(f);
        let found = solve(a, b, n);
        // The handles from what was found; a free one must lie within the stroke's own reach.
        let mut next = 0;
        let c1 = match (tan1, found) {
            (Some(t1), found) => {
                let h = found.map(|x| x[0]);
                next += 1;
                (t1, h)
            }
            (None, Some(x)) => {
                let c = [x[0], x[1]];
                next += 2;
                let d = far(c, p0);
                if !d.is_finite() || d > total * 2.0 {
                    return None;
                }
                (unit(sub(c, p0)).unwrap_or([1.0, 0.0]), Some(d))
            }
            (None, None) => return None,
        };
        let c2 = match (tan2, found) {
            (Some(t2), found) => (t2, found.map(|x| x[next])),
            (None, Some(x)) => {
                let c = [x[next], x[next + 1]];
                let d = far(c, p3);
                if !d.is_finite() || d > total * 2.0 {
                    return None;
                }
                (unit(sub(c, p3)).unwrap_or([-1.0, 0.0]), Some(d))
            }
            (None, None) => return None,
        };
        let ((t1, h1), (t2, h2)) = (c1, c2);
        let (mut h1, mut h2) = (h1.unwrap_or(0.0), h2.unwrap_or(0.0));
        // Handles with no length, pointing backwards, or so long that they cross each other along
        // the way from end to end give a kink or a loop: a third of that way instead.
        let small = long * 1e-6;
        let crossed = dot(mul(t1, h1), sub(p3, p0)) - dot(mul(t2, h2), sub(p3, p0)) > long * long;
        if !(h1.is_finite() && h2.is_finite()) || h1 < small || h2 < small || crossed {
            if tan1.is_none() || tan2.is_none() {
                return None;
            }
            (h1, h2) = (long / 3.0, long / 3.0);
        }
        Some(Piece { from: p0, c1: add(p0, mul(t1, h1)), c2: add(p3, mul(t2, h2)), to: p3, line: false, end: l })
    }

    /// How far (squared) the sample furthest from `piece` is from its place on it, and which.
    fn worst(&self, f: usize, l: usize, piece: &Piece, u: &[f64]) -> (f64, usize) {
        let (mut worst, mut at) = (0.0, f + (l - f) / 2);
        for i in f + 1..l {
            let d = sub(piece.at(u.get(i - f).copied().unwrap_or(0.0)), self.pt(i));
            let d = dot(d, d);
            if d >= worst {
                (worst, at) = (d, i);
            }
        }
        (worst, at)
    }

    /// Moves each sample's place along `piece` towards the point of the curve nearest to it (one
    /// step of Newton's method). False when the places are then no longer in order.
    fn slide(&self, f: usize, piece: &Piece, u: &mut [f64]) -> bool {
        let n = u.len();
        for (k, t) in u.iter_mut().enumerate() {
            if k == 0 || k + 1 == n {
                continue;
            }
            let d = sub(piece.at(*t), self.pt(f + k));
            let (first, second) = piece.slopes(*t);
            let below = dot(first, first) + dot(d, second);
            if below.abs() > 1e-12 {
                *t = (*t - dot(d, first) / below).clamp(0.0, 1.0);
            }
        }
        u.windows(2).all(|w| matches!(w, [a, b] if b > a))
    }
}

/// The pieces as a broken line, for drawing them: points no further than `step` apart along each
/// curve (a straight piece is its two ends), each with how far along the whole line it is (0 at
/// the start, 1 at the end).
pub fn flatten(pieces: &[Piece], step: f64) -> Vec<(P, f64)> {
    let step = if step.is_finite() && step > 0.0 { step } else { 1.0 };
    let mut out: Vec<(P, f64)> = Vec::new();
    let mut so_far = 0.0;
    for piece in pieces {
        if out.is_empty() {
            out.push((piece.from, 0.0));
        }
        // (the handles' polygon is at least as long as the curve)
        let reach = far(piece.from, piece.c1) + far(piece.c1, piece.c2) + far(piece.c2, piece.to);
        let n = if piece.line { 1 } else { ((reach / step).ceil() as usize).clamp(1, 400) };
        let mut last = piece.from;
        for k in 1..=n {
            let p = if k == n { piece.to } else { piece.at(k as f64 / n as f64) };
            so_far += far(last, p);
            last = p;
            out.push((p, so_far));
        }
    }
    if so_far > 0.0 {
        for (_, t) in &mut out {
            *t /= so_far;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same "random" numbers each run, from -0.5 to 0.5.
    struct Shake(u64);

    impl Shake {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 33) as f64) / f64::from(1u32 << 31) - 0.5
        }
    }

    /// Points along `f` (t from 0 to 1) about `step` apart, each shaken by up to `by`.
    fn along(f: impl Fn(f64) -> P, step: f64, by: f64) -> Vec<P> {
        let mut shake = Shake(7);
        let mut out = vec![f(0.0)];
        for i in 1..=4000 {
            let p = f(f64::from(i) / 4000.0);
            if far(p, *out.last().unwrap()) >= step || i == 4000 {
                out.push([p[0] + shake.next() * 2.0 * by, p[1] + shake.next() * 2.0 * by]);
            }
        }
        out
    }

    fn polyline(corners: &[P], step: f64) -> Vec<P> {
        let mut out = vec![corners[0]];
        for w in corners.windows(2) {
            let n = (far(w[0], w[1]) / step).round().max(1.0) as usize;
            for k in 1..=n {
                let t = k as f64 / n as f64;
                out.push([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t]);
            }
        }
        out
    }

    /// How far `p` is from the nearest point of the pieces.
    fn stray(pieces: &[Piece], p: P) -> f64 {
        let flat = flatten(pieces, 0.1);
        flat.windows(2)
            .map(|w| {
                let (a, b) = (w[0].0, w[1].0);
                let ab = sub(b, a);
                let t = if dot(ab, ab) > 0.0 { (dot(sub(p, a), ab) / dot(ab, ab)).clamp(0.0, 1.0) } else { 0.0 };
                far(add(a, mul(ab, t)), p)
            })
            .fold(f64::INFINITY, f64::min)
    }

    fn wave(t: f64) -> P {
        [240.0 * t, 80.0 + 60.0 * (t * std::f64::consts::TAU).sin()]
    }

    #[test]
    fn a_slow_shaky_curve_becomes_a_few_curves_that_stay_by_the_samples() {
        let samples = along(wave, 2.0, 0.5);
        assert!(samples.len() > 150);
        let pieces = Fitter::of(&samples, 1.5);
        assert!(pieces.len() <= 6, "{} pieces for {} samples", pieces.len(), samples.len());
        assert!(pieces.iter().all(|p| !p.line));
        for s in &samples {
            assert!(stray(&pieces, *s) <= 1.5 * 1.05, "a sample is {} away", stray(&pieces, *s));
        }
        // and by the curve the hand meant, the shake left out
        for i in 0..=100 {
            let p = wave(f64::from(i) / 100.0);
            assert!(stray(&pieces, p) <= 1.2, "{} from the wave at {i}", stray(&pieces, p));
        }
        // it begins and ends where the samples do
        assert_eq!((pieces[0].from, pieces.last().unwrap().to), (samples[0], *samples.last().unwrap()));
    }

    #[test]
    fn a_curve_drawn_fast_is_round_between_its_few_samples() {
        let samples = along(wave, 28.0, 0.0);
        assert!(samples.len() < 20);
        let pieces = Fitter::of(&samples, 1.5);
        assert!(pieces.len() <= 6 && pieces.iter().all(|p| !p.line), "{pieces:?}");
        // between two samples the line bends as the wave does, where a broken line cuts across
        for i in 0..=200 {
            let p = wave(f64::from(i) / 200.0);
            assert!(stray(&pieces, p) <= 2.5, "{} from the wave at {i}", stray(&pieces, p));
        }
    }

    /// The samples a mouse gives of `f` drawn slowly: whole pixels, each one once.
    fn pixels(f: impl Fn(f64) -> P) -> Vec<P> {
        let mut out: Vec<P> = Vec::new();
        for i in 0..=4000 {
            let p = f(f64::from(i) / 4000.0);
            let p = [p[0].round(), p[1].round()];
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
        out
    }

    /// No kink where two pieces meet.
    fn smooth(pieces: &[Piece]) -> bool {
        pieces.windows(2).all(|w| {
            let (a, b) = (unit(sub(w[0].to, w[0].c2)), unit(sub(w[1].c1, w[1].from)));
            matches!((a, b), (Some(a), Some(b)) if dot(a, b) > 0.999_999)
        })
    }

    #[test]
    fn a_mouse_s_whole_pixels_do_not_make_corners_of_a_curve() {
        let samples = pixels(wave);
        assert!(samples.len() > 250);
        let pieces = Fitter::of(&samples, 1.5);
        assert!(pieces.len() <= 6 && smooth(&pieces), "{} pieces", pieces.len());
        // loops as small as a signature's, 12 and 20 across
        for r in [6.0, 10.0, 25.0] {
            let pieces = Fitter::of(&pixels(|t| [100.0 + r * (t * 6.0).cos(), 100.0 + r * (t * 6.0).sin()]), 1.5);
            assert!(pieces.len() <= 6 && smooth(&pieces) && pieces.iter().all(|p| !p.line), "radius {r}: {pieces:?}");
        }
        // and a square's corners are still corners
        let square = pixels(|t| {
            let (side, s) = ((t * 3.999).floor(), (t * 3.999).fract() * 120.0);
            [[20.3 + s, 20.4], [140.3, 20.4 + s], [140.3 - s, 140.4], [20.3, 140.4 - s]][side as usize]
        });
        let pieces = Fitter::of(&square, 1.5);
        assert_eq!(pieces.len(), 4, "{pieces:?}");
        assert!(pieces.iter().all(|p| p.line));
    }

    /// How many times the line changes the side it bends to (a wobble changes it twice).
    fn bends(pieces: &[Piece]) -> usize {
        let flat = flatten(pieces, 1.0);
        let mut sides: Vec<bool> = Vec::new();
        for w in flat.windows(3) {
            let (a, b) = (sub(w[1].0, w[0].0), sub(w[2].0, w[1].0));
            let (cross, long) = (a[0] * b[1] - a[1] * b[0], (dot(a, a) * dot(b, b)).sqrt());
            // (a bend the eye sees: tighter than a circle 80 across the screen's pixels)
            if long > 0.0 && (cross / long).abs() > 0.0125 && sides.last() != Some(&(cross > 0.0)) {
                sides.push(cross > 0.0);
            }
        }
        sides.len().saturating_sub(1)
    }

    #[test]
    fn a_shaky_hand_s_curve_has_no_more_bends_than_the_hand_meant() {
        // the wave bends one way, then the other: one change of side
        for (step, by, seed) in [(2.0, 0.5, 7u64), (2.0, 0.5, 12345), (1.0, 0.5, 99), (3.0, 0.4, 5), (2.0, 0.7, 31)] {
            let mut shake = Shake(seed);
            let samples: Vec<P> =
                along(wave, step, 0.0).into_iter().map(|p| [p[0] + shake.next() * 2.0 * by, p[1] + shake.next() * 2.0 * by]).collect();
            let pieces = Fitter::of(&samples, 1.5);
            assert!(pieces.len() <= 5, "{} pieces (step {step}, shake {by}, seed {seed})", pieces.len());
            assert!(bends(&pieces) <= 1, "{} changes of side (step {step}, shake {by}, seed {seed})", bends(&pieces));
        }
        let pieces = Fitter::of(&pixels(wave), 1.5);
        assert!(pieces.len() <= 5 && bends(&pieces) <= 1, "a mouse: {} pieces, {} changes of side", pieces.len(), bends(&pieces));
        let pieces = Fitter::of(&along(wave, 28.0, 0.0), 1.5);
        assert!(pieces.len() <= 4 && bends(&pieces) <= 1, "drawn fast: {} pieces, {} changes of side", pieces.len(), bends(&pieces));
    }

    #[test]
    fn a_stroke_that_goes_out_and_comes_straight_back_keeps_its_turn() {
        // (five samples of a real stroke: out by p to q, back to p, and away)
        let (p, q) = ([86.043_565_719_086_97, -173.744_402_349_100_94], [87.851_850_739_335_35, -179.202_846_445_954_52]);
        let samples = [[80.0, -160.0], p, q, p, [95.0, -185.0]];
        let pieces = Fitter::of(&samples, 1.5);
        assert!(pieces.iter().any(|piece| piece.to == q), "the turn is a point of the line: {pieces:?}");
        for piece in &pieces {
            for k in 0..=20 {
                let at = piece.at(f64::from(k) / 20.0);
                let off = samples.windows(2).map(|w| {
                    let ab = sub(w[1], w[0]);
                    let t = (dot(sub(at, w[0]), ab) / dot(ab, ab)).clamp(0.0, 1.0);
                    far(add(w[0], mul(ab, t)), at)
                });
                assert!(off.fold(f64::INFINITY, f64::min) <= 1.5, "it strays from the samples: {pieces:?}");
            }
        }
    }

    #[test]
    fn a_zigzag_drawn_fast_keeps_its_points() {
        // a sample every 22: three or four to a side
        let corners = [[0.0, 140.0], [50.0, 20.0], [100.0, 140.0], [150.0, 20.0], [200.0, 140.0]];
        let pieces = Fitter::of(&polyline(&corners, 22.0), 1.5);
        assert_eq!(pieces.len(), 4, "{pieces:?}");
        for (piece, corner) in pieces.iter().zip(&corners[1..]) {
            assert_eq!(piece.to, *corner);
        }
    }

    #[test]
    fn a_straight_line_drawn_with_a_shaky_hand_is_one_straight_piece() {
        let samples = along(|t| [240.0 * t, 30.0 + 30.0 * t], 2.0, 0.7);
        let pieces = Fitter::of(&samples, 1.5);
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].line);
        assert_eq!((pieces[0].from, pieces[0].to), (samples[0], *samples.last().unwrap()));
    }

    #[test]
    fn corners_stay_corners_and_their_sides_are_straight() {
        let corners = [[0.0, 140.0], [50.0, 20.0], [100.0, 140.0], [150.0, 20.0], [200.0, 140.0], [240.0, 60.0]];
        let pieces = Fitter::of(&polyline(&corners, 4.0), 1.5);
        assert_eq!(pieces.len(), 5, "{pieces:?}");
        assert!(pieces.iter().all(|p| p.line));
        for (piece, corner) in pieces.iter().zip(&corners[1..]) {
            assert_eq!(piece.to, *corner);
        }
        // a square, and a line that goes out and comes straight back
        let square = polyline(&[[20.0, 20.0], [180.0, 20.0], [180.0, 150.0], [20.0, 150.0], [20.0, 22.0]], 4.0);
        assert_eq!(Fitter::of(&square, 1.5).len(), 4);
        let back = polyline(&[[0.0, 0.0], [80.0, 3.0], [0.0, 6.0]], 3.0);
        let pieces = Fitter::of(&back, 1.5);
        assert!(pieces.iter().any(|p| p.to == [80.0, 3.0]), "the turn is a point of the line: {pieces:?}");
    }

    #[test]
    fn a_tight_loop_is_not_taken_for_a_corner() {
        // a circle of radius 10: it turns a great deal within a few samples, but evenly
        let samples = along(|t| [10.0 * (t * 5.0).cos(), 10.0 * (t * 5.0).sin()], 1.5, 0.0);
        let pieces = Fitter::of(&samples, 1.5);
        assert!(pieces.iter().all(|p| !p.line) && pieces.len() <= 5, "{pieces:?}");
        for s in &samples {
            assert!(stray(&pieces, *s) <= 1.5 * 1.05);
        }
    }

    #[test]
    fn a_small_regular_wobble_is_kept() {
        // 3 high, a wave every 8: larger than the tolerance, so it is the line, not a shake
        let f = |t: f64| [240.0 * t, 110.0 + 3.0 * (t * std::f64::consts::TAU * 30.0).sin()];
        let samples = along(f, 2.0, 0.0);
        let pieces = Fitter::of(&samples, 1.5);
        let flat = flatten(&pieces, 0.25);
        let (low, high) = flat.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), (p, _)| (l.min(p[1]), h.max(p[1])));
        assert!(high - low >= 4.0, "the wobble is {} high", high - low);
        for s in &samples {
            assert!(stray(&pieces, *s) <= 1.5 * 1.05);
        }
    }

    #[test]
    fn curves_that_meet_inside_a_run_share_their_tangent() {
        let samples = along(|t| [300.0 * t, 60.0 * (t * 9.0).sin() + 30.0 * (t * 23.0).cos()], 2.0, 0.2);
        let pieces = Fitter::of(&samples, 1.0);
        assert!(pieces.len() >= 4);
        for w in pieces.windows(2) {
            assert_eq!(w[0].to, w[1].from);
            let (a, b) = (unit(sub(w[0].to, w[0].c2)).unwrap(), unit(sub(w[1].c1, w[1].from)).unwrap());
            assert!(dot(a, b) > 0.999_999, "a kink where two curves meet: {a:?} {b:?}");
        }
    }

    #[test]
    fn what_is_settled_behind_the_pen_never_changes_and_the_end_is_what_was_shown() {
        let samples = along(|t| [600.0 * t, 80.0 * (t * 14.0).sin()], 2.0, 0.3);
        let mut f = Fitter::new(1.5);
        let mut settled: Vec<Piece> = Vec::new();
        for s in &samples {
            f.push(*s);
            let now = f.pieces();
            // every piece settled so far is still there, as it was
            assert!(now.len() >= f.done.len());
            assert_eq!(&now[..settled.len()], &settled[..], "a settled piece moved");
            settled = f.done.clone();
            // and the line always reaches the pen
            assert_eq!(now.last().map(|p| p.to), (f.len() > 1).then_some(*s).or(now.last().map(|p| p.to)));
        }
        assert!(settled.len() >= 4, "a long line settles as it goes: {}", settled.len());
        // fed again, the same samples give the same line
        assert_eq!(Fitter::of(&samples, 1.5), f.pieces());
        // and the pieces still open are few: a look at the line costs little however long it is
        assert!(f.pieces().len() - settled.len() <= 4);
    }

    #[test]
    fn a_line_that_ends_where_it_began_closes_smoothly() {
        let samples = along(|t| [70.0 * (t * 6.2 - 1.5).cos(), 70.0 * (t * 6.2 - 1.5).sin()], 3.0, 0.3);
        let mut f = Fitter::new(1.5);
        for s in &samples {
            f.push(*s);
        }
        let pieces = f.closed();
        let (first, last) = (pieces[0], *pieces.last().unwrap());
        assert_eq!(first.from, last.to);
        assert_eq!(first.from, samples[0]);
        let (out, back) = (unit(sub(first.c1, first.from)).unwrap(), unit(sub(last.to, last.c2)).unwrap());
        assert!(dot(out, back) > 0.999_999, "a kink where the shape closes");
        assert!(pieces.len() <= 8, "{}", pieces.len());
        // a square closes with a corner
        let mut f = Fitter::new(1.5);
        for s in polyline(&[[20.0, 20.0], [180.0, 20.0], [180.0, 150.0], [20.0, 150.0], [20.0, 24.0]], 4.0) {
            f.push(s);
        }
        let square = f.closed();
        assert_eq!(square.len(), 4, "{square:?}");
        assert!(square.iter().all(|p| p.line));
    }

    #[test]
    fn junk_and_tiny_strokes_give_nothing_or_a_line_and_never_fail() {
        assert!(Fitter::of(&[], 1.5).is_empty());
        assert!(Fitter::of(&[[3.0, 4.0]], 1.5).is_empty());
        assert!(Fitter::of(&[[3.0, 4.0], [3.0, 4.0], [3.0, 4.0]], 1.5).is_empty());
        assert!(Fitter::of(&[[f64::NAN, 1.0], [f64::INFINITY, 2.0], [1e300, 0.0]], 1.5).is_empty());
        let two = Fitter::of(&[[0.0, 0.0], [f64::NAN, f64::NAN], [10.0, 0.0]], 1.5);
        assert_eq!(two.len(), 1);
        assert!(two[0].line);
        assert_eq!(Fitter::of(&along(wave, 3.0, 0.4), 1e30).len(), 1, "a huge tolerance: one line from end to end");
        for tolerance in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-30, 1e30] {
            let pieces = Fitter::of(&along(wave, 3.0, 0.4), tolerance);
            assert!(!pieces.is_empty());
            assert!(pieces.iter().all(|p| [p.from, p.c1, p.c2, p.to].iter().flatten().all(|v| v.is_finite())));
        }
        let mut f = Fitter::new(1.5);
        assert!(f.closed().is_empty());
        f.push([1.0, 1.0]);
        assert!(f.closed().is_empty());
        assert!(flatten(&[], 1.0).is_empty());
        assert_eq!(flatten(&two, f64::NAN).len(), 2);
    }

    #[test]
    fn a_very_long_stroke_is_fitted_in_good_time() {
        // 20 000 samples of a scribble, and as many of one straight line
        let scribble = along(|t| [4000.0 * t + 40.0 * (t * 900.0).sin(), 40.0 * (t * 700.0).cos()], 0.5, 0.2);
        let started = std::time::Instant::now();
        let mut f = Fitter::new(1.5);
        for s in scribble.iter().cycle().take(20_000) {
            f.push(*s);
        }
        let pieces = f.pieces();
        assert!(!pieces.is_empty());
        let mut f = Fitter::new(1.5);
        for i in 0..20_000 {
            f.push([f64::from(i) * 0.7, f64::from(i) * 0.2]);
        }
        assert_eq!(f.pieces().len(), 1);
        assert!(started.elapsed().as_secs_f64() < 5.0, "it took {:?}", started.elapsed());
    }
}
