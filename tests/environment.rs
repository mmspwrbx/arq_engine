use arq_engine::sky::{Environment, Sky};
#[test]
fn climate_is_deterministic_and_wind_keeps_running_with_clock_paused() {
    let config = Environment {
        day: 80.25,
        elapsed: 0.,
        rate: 0.,
        wind: 1.,
        latitude: 35.,
        temperature: [10., 12., 100.],
        weather: [(0., 0.), (0.3, 0.2), (0.96, 0.4), (0.4, 0.6)],
        wind_direction: [1., 0.],
        lunar_epoch: 0.,
    };
    let mut a = Sky::new(config);
    let mut b = Sky::new(config);
    let mut prev = 0.;
    for _ in 0..120 {
        let env = a.advance(1. / 60.);
        assert_eq!(env, b.advance(1. / 60.));
        assert!(env.iter().all(|v| v.is_finite()));
        assert!(env[4].w > prev);
        prev = env[4].w;
    }
    assert_eq!(a.day, config.day);
    a.weather = 2;
    assert!(a.advance(0.5)[3].x > b.advance(0.5)[3].x);
}
