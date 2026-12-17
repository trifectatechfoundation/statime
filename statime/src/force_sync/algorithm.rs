use std::marker::PhantomData;
use std::sync::Mutex;
use std::task::Poll;
use std::{fmt::Debug, task::Waker};

use statime_base::{Clock, ClockId, Controller, Duration, Link, LinkId, StdController, TAI};

pub(crate) struct SingleShotController<C> {
    pub(super) clock: C,
    waker: Mutex<Option<Waker>>,
    measurements: Mutex<Vec<Duration>>,
    min_agreeing: usize,
}

impl<C> SingleShotController<C> {
    pub fn new(clock: C, minimum_agreeing: usize, expected_sources: usize) -> Self {
        Self {
            clock,
            waker: Mutex::default(),
            measurements: Mutex::default(),
            min_agreeing: minimum_agreeing.max(expected_sources / 2),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum MeasurementState {
    NeedBoth,
    NeedSingle,
    HaveForward(Duration),
    HaveBackward(Duration),
}

pub(crate) struct SingleShotSourceController<C, ControllerRef> {
    phantom: PhantomData<C>,
    id: LinkId,
    controller: ControllerRef,
    state: Mutex<SingleShotSourceState>,
    ignore: bool,
}

struct SingleShotSourceState {
    state: MeasurementState,
    done: bool,
}

impl<C: Clock<TAI>> SingleShotController<C> {
    const ASSUMED_UNCERTAINTY: Duration = Duration::from_seconds_nanos(0, 500_000_000);

    fn try_steer(&self) {
        struct Event {
            offset: Duration,
            count: isize,
        }

        tracing::trace!("Checking whether we can steer");

        let measurements = self.measurements.lock().unwrap();

        if measurements.len() < self.min_agreeing {
            tracing::trace!("Not enough events");
            return;
        }

        let mut events: Vec<_> = measurements
            .iter()
            .copied()
            .flat_map(|m| {
                [
                    Event {
                        offset: m - Self::ASSUMED_UNCERTAINTY,
                        count: 1,
                    },
                    Event {
                        offset: m + Self::ASSUMED_UNCERTAINTY,
                        count: -1,
                    },
                ]
                .into_iter()
            })
            .collect();
        events.sort_by_key(|a| a.offset);

        let mut peak = 0;
        let mut peak_offset = events[0].offset;
        let mut cur = 0;
        for ev in events {
            cur += ev.count;
            if cur > peak {
                peak = cur;
                peak_offset = ev.offset;
            }
        }

        tracing::trace!("Checked events, peak with {peak}");

        if peak as usize >= self.min_agreeing {
            let mut sum = 0.0;
            let mut count = 0;
            for source in measurements.iter().copied() {
                if (source - peak_offset).abs() <= Self::ASSUMED_UNCERTAINTY {
                    count += 1;
                    sum += source.as_seconds();
                }
            }

            let avg_offset = Duration::from_f64_seconds(sum / f64::from(count));
            self.offer_clock_change(avg_offset);

            std::process::exit(0);
        }
    }
}

impl<C: Clock<TAI>> Controller for SingleShotController<C> {
    type Clock = C;
    type Link<ControllerRef: AsRef<Self>> = SingleShotSourceController<C, ControllerRef>;
    type Error = std::convert::Infallible;
    type ClockConfig = ();
    type LinkConfig = statime_algo::LinkConfig;
    type TrackedLinkConfig = statime_algo::TrackedLinkConfig;

    fn add_clock(
        &self,
        _clock: Self::Clock,
        _config: Self::ClockConfig,
    ) -> Result<statime_base::ClockId, Self::Error> {
        panic!("Multi clock support is not yet implemented in force-sync");
    }

    fn remove_clock(&self, _clock_id: statime_base::ClockId) -> Result<(), Self::Error> {
        panic!("Multi clock support is not yet implemented in force-sync");
    }

    fn create_tracked_link<ControllerRef: AsRef<Self>>(
        this: ControllerRef,
        clock_a: statime_base::ClockId,
        clock_b: Option<statime_base::ClockId>,
        config: Self::LinkConfig,
        _tracked_config: Self::TrackedLinkConfig,
    ) -> Result<Self::Link<ControllerRef>, Self::Error> {
        assert!(
            clock_b.is_none(),
            "Multi clock support is not yet implemented in force-sync"
        );

        Ok(SingleShotSourceController {
            phantom: PhantomData,
            id: LinkId::new(clock_a, ClockId::new()).unwrap(),
            controller: this,
            state: Mutex::new(SingleShotSourceState {
                state: MeasurementState::NeedBoth,
                done: false,
            }),
            ignore: config.period.is_some(),
        })
    }

    fn create_untracked_link<ControllerRef: AsRef<Self>>(
        this: ControllerRef,
        clock_a: statime_base::ClockId,
        clock_b: Option<statime_base::ClockId>,
        config: Self::LinkConfig,
    ) -> Result<Self::Link<ControllerRef>, Self::Error> {
        assert!(
            clock_b.is_none(),
            "Multi clock support is not yet implemented in force-sync"
        );

        Ok(SingleShotSourceController {
            phantom: PhantomData,
            id: LinkId::new(clock_a, ClockId::new()).unwrap(),
            controller: this,
            state: Mutex::new(SingleShotSourceState {
                state: MeasurementState::NeedSingle,
                done: false,
            }),
            ignore: config.period.is_some(),
        })
    }

    fn clock_snapshot(
        &self,
        _clock: statime_base::ClockId,
    ) -> Result<statime_base::TimeSnapshot, Self::Error> {
        Ok(statime_base::TimeSnapshot::default())
    }

    fn run<Fut: Future<Output = ()> + Send, F: Send + Fn(core::time::Duration) -> Fut>(
        this: impl AsRef<Self> + Send,
        _sleep: F,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send {
        core::future::poll_fn(move |context| {
            let this = this.as_ref();
            *this.waker.lock().unwrap() = Some(context.waker().clone());
            this.try_steer();
            Poll::Pending
        })
    }
}

impl<C: Clock<TAI>> StdController for SingleShotController<C> {
    fn active_links(&self) -> std::vec::Vec<statime_base::ActiveLinkData> {
        vec![]
    }
}

impl<C: Clock<TAI>, ControllerRef: AsRef<SingleShotController<C>>> Link
    for SingleShotSourceController<C, ControllerRef>
{
    type Error = std::convert::Infallible;

    fn measurement(
        &self,
        measurement: statime_base::Measurement,
        direction: statime_base::Direction,
    ) -> Result<(), Self::Error> {
        let mut state = self.state.lock().unwrap();
        if self.ignore || state.done {
            return Ok(());
        }
        let offset = match direction {
            statime_base::Direction::Forward => {
                measurement.recv_timestamp - measurement.send_timestamp
            }
            statime_base::Direction::Reverse => {
                measurement.send_timestamp - measurement.recv_timestamp
            }
        };
        match (direction, state.state) {
            (_, MeasurementState::NeedSingle) => {
                tracing::debug!("Got time for source: {offset}");
                state.done = true;
                self.controller
                    .as_ref()
                    .measurements
                    .lock()
                    .unwrap()
                    .push(offset);
                if let Some(waker) = self.controller.as_ref().waker.lock().unwrap().take() {
                    waker.wake();
                }
            }
            (statime_base::Direction::Forward, MeasurementState::NeedBoth) => {
                tracing::debug!("Got forward offset for source: {offset}");
                state.state = MeasurementState::HaveForward(offset);
            }
            (statime_base::Direction::Reverse, MeasurementState::NeedBoth) => {
                tracing::debug!("Got backward offset for source: {offset}");
                state.state = MeasurementState::HaveBackward(offset);
            }
            (statime_base::Direction::Forward, MeasurementState::HaveBackward(other))
            | (statime_base::Direction::Reverse, MeasurementState::HaveForward(other)) => {
                tracing::debug!("Got complete offset for source: {offset}, {other}");
                state.done = true;
                self.controller
                    .as_ref()
                    .measurements
                    .lock()
                    .unwrap()
                    .push((offset + other) / 2);
                if let Some(waker) = self.controller.as_ref().waker.lock().unwrap().take() {
                    waker.wake();
                }
            }
            _ => {
                // Ignore superflous measurements.
            }
        }
        Ok(())
    }

    fn external_data_update(
        &self,
        _root_delay: Duration,
        _leap_status: Option<statime_base::LeapStatus>,
        _usable: bool,
    ) -> Result<(), Self::Error> {
        Ok(())
    }

    fn active(&self) -> Result<bool, Self::Error> {
        Ok(true)
    }

    fn importance(&self) -> Result<Option<f64>, Self::Error> {
        Ok(None)
    }

    fn estimated_delay(&self) -> Result<Option<Duration>, Self::Error> {
        Ok(None)
    }

    fn measured_offset(&self) -> Result<Duration, Self::Error> {
        Ok(Duration::ZERO)
    }

    fn time_of_last_measurement(
        &self,
    ) -> Result<Option<statime_base::Timestamp<TAI>>, Self::Error> {
        Ok(None)
    }

    fn desired_poll_interval(&self) -> Result<Duration, Self::Error> {
        let state = self.state.lock().unwrap();
        Ok(if state.done {
            Duration::from_raw_steps(i128::MAX)
        } else {
            Duration::ZERO
        })
    }

    fn id(&self) -> statime_base::LinkId {
        self.id
    }
}
