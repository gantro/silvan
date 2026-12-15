use super::{Instance, PreparedScene, Renderer};

pub(super) const CHUNK_SIZE: u64 = 64 * 1024;

fn bytes(count: usize) -> u64 {
    (count * size_of::<Instance>()) as u64
}

// Write maximal runs of changed records. Compare packed bytes so -0 and
// other distinct float encodings are preserved exactly. Append any new tail
// to the last dirty run without sending unchanged records between runs.
fn update_instances(
    mirror: &mut Vec<Instance>,
    next: &[Instance],
    mut write: impl FnMut(usize, &[Instance]),
) {
    let common = mirror.len().min(next.len());
    // Logical extent compared, independent of a short-circuit or a second pass.
    silvan_schema::profile::RenderMetric::ComparedBytes.add(bytes(common));
    let mut start = 0;
    if bytemuck::cast_slice::<_, u8>(&mirror[..common])
        == bytemuck::cast_slice::<_, u8>(&next[..common])
    {
        start = common;
    } else {
        for i in 0..common {
            if bytemuck::bytes_of(&mirror[i]) == bytemuck::bytes_of(&next[i]) {
                if start < i {
                    write(start, &next[start..i]);
                    mirror[start..i].copy_from_slice(&next[start..i]);
                }
                start = i + 1;
            }
        }
    }
    if start < next.len() {
        write(start, &next[start..]);
        mirror[start..common].copy_from_slice(&next[start..common]);
        mirror.extend_from_slice(&next[common..]);
    }
}

impl Renderer {
    // Compare against the last encoded frame. A scene can be replaced several
    // times before presentation, including on resize and surface retries.
    pub(super) fn upload_instances(
        &mut self,
        scene: &mut PreparedScene,
        encoder: &mut wgpu::CommandEncoder,
    ) {
        #[cfg(feature = "headless")]
        {
            self.upload = Default::default();
        }
        let Some(mut next) = scene.pending.take() else {
            return;
        };
        #[cfg(feature = "headless")]
        let start = self.profiling.then(std::time::Instant::now);
        self.changed.clear();
        let mut written_bytes = 0u64;
        update_instances(&mut scene.instance_data, &next, |index, changed| {
            written_bytes += std::mem::size_of_val(changed) as u64;
            self.changed.push(index..index + changed.len());
        });
        #[cfg(feature = "headless")]
        let mut writes = 0;
        let mut remaining = self.changed.as_slice();
        let mut staged = false;
        while let Some(first) = remaining.first() {
            #[cfg(feature = "headless")]
            {
                writes += 1;
            }
            // Pack adjacent entries of the dirty range list into a single
            // mapping. A large contiguous run goes straight to the queue.
            let mut count = 1;
            let mut size = bytes(first.len());
            for next in &remaining[1..] {
                let total = size + bytes(next.len());
                if total > CHUNK_SIZE {
                    break;
                }
                count += 1;
                size = total;
            }
            let (batch, rest) = remaining.split_at(count);
            remaining = rest;
            if count == 1 {
                self.queue.write_buffer(
                    &scene.instances,
                    bytes(first.start),
                    bytemuck::cast_slice(&next[first.clone()]),
                );
                continue;
            }
            staged = true;
            let slice = self.staging.allocate(
                wgpu::BufferSize::new(size).unwrap(),
                wgpu::BufferSize::new(wgpu::COPY_BUFFER_ALIGNMENT).unwrap(),
            );
            let mut mapped = slice
                .get_mapped_range_mut()
                .expect("mapped staging allocation");
            let mut cursor = 0;
            for range in batch {
                let data = bytemuck::cast_slice(&next[range.clone()]);
                mapped
                    .slice(cursor..cursor + data.len())
                    .copy_from_slice(data);
                encoder.copy_buffer_to_buffer(
                    slice.buffer(),
                    slice.offset() + cursor as u64,
                    &scene.instances,
                    bytes(range.start),
                    data.len() as u64,
                );
                cursor += data.len();
            }
        }
        if staged {
            self.staging.finish_and_recall_on_submit(encoder);
            self.staging.discard_free_chunks();
        }
        silvan_schema::profile::Counter::InstanceBytes.add(written_bytes);
        #[cfg(feature = "headless")]
        {
            self.upload = crate::InstanceUpload {
                payload_bytes: bytes(next.len()),
                written_bytes,
                changed_ranges: self.changed.len() as u64,
                write_calls: writes,
                cpu_time: start.map(|s| s.elapsed()),
            };
        }
        if next.capacity() * size_of::<Instance>() <= 2 * 1024 * 1024 {
            next.clear();
            self.instance_scratch = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    #[test]
    fn changes_are_byte_exact_and_can_reuse_an_inactive_tail() {
        let mut mirror = vec![Instance::zeroed(); 4];
        let mut next = mirror.clone();
        next[0].rect[0] = -0.;
        next[2].uv[3] = f32::from_bits(0x7fc00001);
        let mut runs = vec![];
        update_instances(&mut mirror, &next, |i, data| runs.push(i..i + data.len()));
        assert_eq!(runs, [0..1, 2..3]);
        for len in [0, 1, 4] {
            update_instances(&mut mirror, &next[..len], |_, _| panic!("unchanged bytes"));
        }
        next[2].uv[3] = f32::from_bits(0x7fc00002);
        runs.clear();
        update_instances(&mut mirror, &next, |i, data| runs.push(i..i + data.len()));
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0], 2..3);
    }
}
