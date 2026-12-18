use vastu_render::prepare::ShadowFocus;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ShadowUpdate {
    Reuse,
    Refit,
    Rebuild,
}

#[derive(Default)]
pub(crate) struct ShadowCache {
    pub(crate) focus: Option<ShadowFocus>,
    pub(crate) dirty: bool,
}

impl ShadowCache {
    pub(crate) fn update(&mut self, ideal: Option<ShadowFocus>, exact: bool) -> ShadowUpdate {
        if std::mem::take(&mut self.dirty) {
            self.focus = ideal;
            return ShadowUpdate::Rebuild;
        }
        if self.focus == ideal {
            return ShadowUpdate::Reuse;
        }
        let Some(ideal) = ideal else {
            self.focus = None;
            return ShadowUpdate::Reuse;
        };
        if !exact && let Some(cached) = self.focus {
            // Compare against the rendered crop so many small moves accumulate.
            // Use 10% of the cached tile's half-width or 12.5% magnification.
            let [dx, dy] = std::array::from_fn(|i| ideal.center[i] - cached.center[i]);
            let movement = dx.abs().max(dy.abs()) * cached.scale;
            let zoom = ideal.scale / cached.scale;
            if movement <= 0.10 && (1.0 / 1.125..=1.125).contains(&zoom) {
                return ShadowUpdate::Reuse;
            }
        }
        self.focus = Some(ideal);
        ShadowUpdate::Refit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_the_rendered_crop_until_pan_or_zoom_crosses_the_threshold() {
        let focus = |x, y, scale| {
            Some(ShadowFocus {
                center: [x, y],
                scale,
            })
        };
        let mut cache = ShadowCache {
            dirty: true,
            ..ShadowCache::default()
        };
        assert_eq!(
            cache.update(focus(0., 0., 10.), false),
            ShadowUpdate::Rebuild
        );
        for step in 1..=4 {
            assert_eq!(
                cache.update(focus(0., step as f32 * 0.002, 11.), false),
                ShadowUpdate::Reuse
            );
            assert_eq!(cache.focus, focus(0., 0., 10.));
        }
        assert_eq!(
            cache.update(focus(0., 0.012, 11.), false),
            ShadowUpdate::Refit
        );
        assert_eq!(
            cache.update(focus(0., 0.012, 9.), false),
            ShadowUpdate::Refit
        );
        assert_eq!(cache.update(None, false), ShadowUpdate::Reuse);
        assert_eq!(cache.focus, None);
        assert_eq!(
            cache.update(focus(0., 0.012, 9.), false),
            ShadowUpdate::Refit
        );
        assert_eq!(
            cache.update(focus(0., 0.013, 9.), true),
            ShadowUpdate::Refit
        );
        assert_eq!(
            cache.update(focus(0., 0.013, 9.), true),
            ShadowUpdate::Reuse
        );
        cache.dirty = true;
        assert_eq!(
            cache.update(focus(0., 0.013, 9.), false),
            ShadowUpdate::Rebuild
        );
    }
}
