//! Bounding volume hierarchy (BVH): a tree of boxes around a mesh's triangles.
//!
//! The root box holds the whole mesh. Each box is split into two smaller ones,
//! each holding half of the triangles, until a box holds only a few. A ray that
//! misses a box cannot hit anything inside it, so the whole branch is skipped.
//!
//! The ray/box slab test and tree traversal follow Kay and Kajiya, "Ray tracing
//! complex scenes" (1986). The flattened node layout follows Pharr, Jakob and
//! Humphreys, Physically Based Rendering, 4th ed., chapter 7.

use crate::ray::Ray;
use glam::Vec3;
use std::ops::Range;

/// Axis-aligned bounding box: the space between two corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    /// Box containing nothing. Growing it to fit something gives exactly that.
    pub const EMPTY: Self = Self {
        min: Vec3::INFINITY,
        max: Vec3::NEG_INFINITY,
    };

    pub fn around(points: &[Vec3]) -> Self {
        points.iter().fold(Self::EMPTY, |b, &p| b.including(p))
    }

    pub fn including(self, point: Vec3) -> Self {
        Self {
            min: self.min.min(point),
            max: self.max.max(point),
        }
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Box with every side moved outward by `amount`.
    pub fn padded(self, amount: f32) -> Self {
        Self {
            min: self.min - amount,
            max: self.max + amount,
        }
    }

    /// 0, 1 or 2 for x, y or z.
    fn longest_axis(&self) -> usize {
        (self.max - self.min).max_position()
    }
}

/// One box in the tree: 32 bytes, so two fit in a typical 64-byte cache line.
#[derive(Debug, Clone, Copy)]
struct Node {
    min: [f32; 3],
    /// In a leaf, the position of its first triangle. Otherwise, the position
    /// of the right child. The left child always comes right after its parent,
    /// so it does not need to be stored.
    first_or_right: u32,
    max: [f32; 3],
    /// Number of triangles in a leaf, or 0 if this node has children.
    count: u32,
}

/// Slightly enlarges the exit distance in the slab test, by more than its
/// rounding error, so a ray through the very edge of a box is never missed.
const ROUNDING: f32 = 1.0 + 4.0 * f32::EPSILON;

impl Node {
    /// Slab test. A box is the overlap of three slabs, one per axis, where a
    /// slab is the space between two parallel planes. The ray is inside the box
    /// where it is inside all three slabs at once: from the last entry to the
    /// first exit. If the last entry comes after the first exit, it misses.
    ///
    /// Returns the distance where the ray enters the box (or `t_min` if it
    /// starts inside). `inverse` is 1 / direction, worked out once per ray
    /// because multiplying is faster than dividing.
    #[inline]
    fn slab_test(&self, origin: Vec3, inverse: Vec3, t_min: f32, t_max: f32) -> Option<f32> {
        let (origin, inverse) = (origin.to_array(), inverse.to_array());
        let (mut enter, mut exit) = (t_min, t_max);
        for axis in 0..3 {
            // Going in the negative direction, the ray meets the max side first.
            let (near, far) = if inverse[axis] >= 0.0 {
                (self.min[axis], self.max[axis])
            } else {
                (self.max[axis], self.min[axis])
            };
            let t_near = (near - origin[axis]) * inverse[axis];
            let t_far = (far - origin[axis]) * inverse[axis] * ROUNDING;
            // A ray parallel to a slab has an infinite inverse. That gives
            // infinities that work out correctly, except when the ray lies
            // exactly in one of the planes: 0 * infinity is NaN. Comparisons
            // with NaN are always false, so `enter` and `exit` keep their
            // values and the ray counts as inside the slab.
            if t_near > enter {
                enter = t_near;
            }
            if t_far < exit {
                exit = t_far;
            }
        }
        (enter <= exit).then_some(enter)
    }
}

#[derive(Debug, Clone)]
pub struct Bvh {
    /// The tree in depth-first order. The root is first.
    nodes: Vec<Node>,
}

/// More than enough for any tree: splitting in half each time, even 4 billion
/// triangles would be only 32 levels deep.
const MAX_DEPTH: usize = 64;

impl Bvh {
    /// Builds a tree over triangles with the given bounding boxes, with at most
    /// `max_leaf` triangles in each leaf.
    ///
    /// Also returns the order to put the triangles in. Leaves refer to a range
    /// of triangles, so each leaf's triangles must be next to each other.
    pub fn build(boxes: &[Aabb], max_leaf: usize) -> (Self, Vec<u32>) {
        assert!(max_leaf >= 1, "a leaf must be allowed to hold a triangle");
        assert!(boxes.len() < u32::MAX as usize, "too many triangles");
        let centers: Vec<Vec3> = boxes.iter().map(|b| (b.min + b.max) * 0.5).collect();
        let mut order: Vec<u32> = (0..boxes.len() as u32).collect();
        let mut bvh = Self { nodes: Vec::new() };
        if !boxes.is_empty() {
            bvh.add_node(boxes, &centers, &mut order, 0, max_leaf);
        }
        (bvh, order)
    }

    /// Adds the node holding the triangles in `order`, then everything below
    /// it. `first` is where `order` starts within the whole list.
    fn add_node(
        &mut self,
        boxes: &[Aabb],
        centers: &[Vec3],
        order: &mut [u32],
        first: usize,
        max_leaf: usize,
    ) {
        let bounds = order
            .iter()
            .fold(Aabb::EMPTY, |b, &i| b.union(boxes[i as usize]));
        let index = self.nodes.len();
        self.nodes.push(Node {
            min: bounds.min.to_array(),
            first_or_right: first as u32,
            max: bounds.max.to_array(),
            count: order.len() as u32,
        });
        if order.len() <= max_leaf {
            return; // a leaf
        }

        // Median split: along the axis where the triangles are most spread out,
        // put the half with the lower centers on the left and the rest on the
        // right. This only partly sorts the list, which is all that is needed.
        let axis = order
            .iter()
            .fold(Aabb::EMPTY, |b, &i| b.including(centers[i as usize]))
            .longest_axis();
        let middle = order.len() / 2;
        order.select_nth_unstable_by(middle, |&a, &b| {
            centers[a as usize][axis].total_cmp(&centers[b as usize][axis])
        });

        let (left, right) = order.split_at_mut(middle);
        self.add_node(boxes, centers, left, first, max_leaf);
        let right_index = self.nodes.len() as u32;
        self.add_node(boxes, centers, right, first + middle, max_leaf);
        self.nodes[index].first_or_right = right_index;
        self.nodes[index].count = 0;
    }

    /// Visits the leaves whose boxes the ray passes through, nearest box first.
    ///
    /// `hit_leaf` gets a range of triangles and the closest hit distance so
    /// far, and returns the new closest distance. Boxes that start beyond it
    /// are skipped, since nothing in them could be closer. `on_box_test` is
    /// called for every slab test, for counting them; an empty function costs
    /// nothing.
    #[inline]
    pub fn traverse(
        &self,
        ray: &Ray,
        t_min: f32,
        t_max: f32,
        mut on_box_test: impl FnMut(),
        mut hit_leaf: impl FnMut(Range<usize>, f32) -> f32,
    ) {
        let inverse = ray.direction.recip();
        let mut closest = t_max;
        let mut test = |index: usize, closest: f32| {
            on_box_test();
            self.nodes[index].slab_test(ray.origin, inverse, t_min, closest)
        };
        if self.nodes.is_empty() || test(0, closest).is_none() {
            return;
        }

        // Boxes the ray passes through that are still to be visited, with the
        // distance where it enters each one.
        let mut waiting = [(0usize, 0.0f32); MAX_DEPTH];
        let mut waiting_count = 0;
        let mut index = 0;
        loop {
            let node = &self.nodes[index];
            let mut next = None;
            if node.count > 0 {
                let first = node.first_or_right as usize;
                closest = hit_leaf(first..first + node.count as usize, closest);
            } else {
                let (left, right) = (index + 1, node.first_or_right as usize);
                next = match (test(left, closest), test(right, closest)) {
                    (Some(t_left), Some(t_right)) => {
                        // Go into the nearer box now and save the other. A hit
                        // in the near one often rules out the far one.
                        let (near, far) = if t_left <= t_right {
                            (left, (right, t_right))
                        } else {
                            (right, (left, t_left))
                        };
                        waiting[waiting_count] = far;
                        waiting_count += 1;
                        Some(near)
                    }
                    (Some(_), None) => Some(left),
                    (None, Some(_)) => Some(right),
                    (None, None) => None,
                };
            }
            // At a dead end, go back to the last box that was saved, unless a
            // closer hit has been found since.
            while next.is_none() {
                if waiting_count == 0 {
                    return;
                }
                waiting_count -= 1;
                let (saved, enter) = waiting[waiting_count];
                if enter <= closest {
                    next = Some(saved);
                }
            }
            index = next.unwrap_or_default();
        }
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(min: Vec3, max: Vec3) -> Node {
        Node {
            min: min.to_array(),
            first_or_right: 0,
            max: max.to_array(),
            count: 1,
        }
    }

    fn slab(node: &Node, origin: Vec3, direction: Vec3) -> Option<f32> {
        node.slab_test(origin, direction.recip(), 0.0, f32::INFINITY)
    }

    #[test]
    fn node_is_32_bytes() {
        assert_eq!(size_of::<Node>(), 32);
    }

    #[test]
    fn slab_test_hits_and_misses() {
        let cube = node(Vec3::NEG_ONE, Vec3::ONE);
        let from = Vec3::new(0.0, 0.0, -5.0);
        assert_eq!(slab(&cube, from, Vec3::Z), Some(4.0));
        assert_eq!(slab(&cube, from, Vec3::NEG_Z), None); // behind
        assert_eq!(slab(&cube, from, Vec3::X), None);
        assert_eq!(slab(&cube, Vec3::new(1.5, 0.0, -5.0), Vec3::Z), None);
        // Enters through a corner region only if all three slabs overlap.
        assert!(slab(&cube, from, Vec3::new(0.2, 0.2, 1.0)).is_some());
        assert!(slab(&cube, from, Vec3::new(0.3, 0.0, 1.0)).is_none());
        // Starting inside counts as entering right away.
        assert_eq!(
            slab(&cube, Vec3::ZERO, Vec3::new(0.3, -0.5, 0.1)),
            Some(0.0)
        );
        // Too far away.
        assert_eq!(cube.slab_test(from, Vec3::Z.recip(), 0.0, 3.0), None);
    }

    #[test]
    fn slab_test_flat_box() {
        // A flat, axis-aligned triangle has a box with no thickness.
        let flat = node(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 1.0));
        assert_eq!(
            slab(&flat, Vec3::new(0.5, 3.0, 0.5), Vec3::NEG_Y),
            Some(3.0)
        );
        assert!(slab(&flat, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.5, -1.0, 0.3)).is_some());
        assert!(slab(&flat, Vec3::new(2.0, 3.0, 0.0), Vec3::NEG_Y).is_none());
    }

    #[test]
    fn slab_test_ray_lying_exactly_in_a_side() {
        // These give 0 * infinity = NaN. All three touch the box.
        let cube = node(Vec3::NEG_ONE, Vec3::ONE);
        for side in [-1.0, 1.0] {
            for zero in [0.0, -0.0] {
                let origin = Vec3::new(side, 0.0, -5.0);
                let hit = slab(&cube, origin, Vec3::new(zero, 0.0, 1.0));
                assert_eq!(hit, Some(4.0), "side {side}, direction {zero}");
            }
        }
        let flat = node(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 0.0, 1.0));
        let along = slab(&flat, Vec3::new(-5.0, 0.0, 0.0), Vec3::X);
        assert_eq!(along, Some(4.0));
    }

    /// Small boxes scattered around, some of them exactly on top of each other.
    fn scattered_boxes(count: usize) -> Vec<Aabb> {
        (0..count)
            .map(|i| {
                let i = (i / 3 * 3) as f32;
                let p = Vec3::new((i * 0.37).sin(), (i * 0.73).cos(), (i * 1.31).sin()) * 10.0;
                Aabb::around(&[p, p + 0.1])
            })
            .collect()
    }

    #[test]
    fn tree_is_well_formed_for_every_leaf_size() {
        for count in [1, 2, 3, 7, 1000] {
            let boxes = scattered_boxes(count);
            for max_leaf in [1, 2, 4, 8, 16, 32] {
                let (bvh, order) = Bvh::build(&boxes, max_leaf);

                // Every triangle is in the order exactly once.
                let mut sorted = order.clone();
                sorted.sort();
                assert!(sorted.iter().copied().eq(0..count as u32));

                // Walk the whole tree. Leaves must cover the triangles in order
                // with no gaps, and every box must fit inside its parent's.
                let mut covered = 0;
                let mut to_visit = vec![(0, 1, bvh.nodes[0])];
                while let Some((index, depth, parent)) = to_visit.pop() {
                    assert!(depth < MAX_DEPTH);
                    let node = bvh.nodes[index];
                    for axis in 0..3 {
                        assert!(node.min[axis] >= parent.min[axis]);
                        assert!(node.max[axis] <= parent.max[axis]);
                    }
                    let first = node.first_or_right as usize;
                    if node.count == 0 {
                        to_visit.push((first, depth + 1, node));
                        to_visit.push((index + 1, depth + 1, node));
                        continue;
                    }
                    assert!(node.count as usize <= max_leaf);
                    assert_eq!(first, covered);
                    covered += node.count as usize;
                    for &i in &order[first..covered] {
                        let b = boxes[i as usize];
                        assert!(b.min.cmpge(Vec3::from(node.min)).all());
                        assert!(b.max.cmple(Vec3::from(node.max)).all());
                    }
                }
                assert_eq!(covered, count);
            }
        }
    }

    #[test]
    fn empty_tree_visits_nothing() {
        let (bvh, _) = Bvh::build(&[], 4);
        let ray = Ray::new(Vec3::ZERO, Vec3::X);
        bvh.traverse(
            &ray,
            0.0,
            f32::INFINITY,
            || {},
            |_, _| panic!("visited a leaf"),
        );
    }

    #[test]
    fn traversal_skips_boxes_behind_the_closest_hit() {
        // A row of 64 boxes. Pretend the first one visited is hit right away.
        let boxes: Vec<Aabb> = (0..64)
            .map(|i| {
                Aabb::around(&[
                    Vec3::new(i as f32, 0.0, 0.0),
                    Vec3::new(i as f32 + 0.5, 1.0, 1.0),
                ])
            })
            .collect();
        let (bvh, order) = Bvh::build(&boxes, 1);
        let ray = Ray::new(Vec3::new(-1.0, 0.5, 0.5), Vec3::X);
        let mut visited = Vec::new();
        bvh.traverse(
            &ray,
            0.0,
            f32::INFINITY,
            || {},
            |range, _| {
                visited.push(order[range.start]);
                1.0
            },
        );
        assert_eq!(visited, [0]);
    }
}
