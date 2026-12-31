use super::*;

#[test]
fn quality_observer_survives_attempts_without_capturing_private_content() {
    let observed = Arc::new(Mutex::new(None));
    let sink = observed.clone();
    let expected = json!({"input":"public prompt","model":"example"});
    let context = TraceContext {
        quality: Some(Arc::new(QualityCapture {
            expected: expected.as_object().unwrap().clone(),
            observer: Arc::new(move |event| {
                if let ProbeEvent::Request(v) = event {
                    *sink.lock().unwrap() = Some(v);
                }
            }),
        })),
        ..Default::default()
    };
    let exchange = context.attempt(1).exchange("http_sse");
    assert!(exchange.is_quality_check());
    assert!(!exchange.is_enabled());
    let wire = json!({"input":"private substitution","model":"example","client_metadata":{"id":"hidden"},"cookie":"private"});
    exchange.quality_body(wire.as_object().unwrap());
    assert_eq!(
        observed.lock().unwrap().as_ref().unwrap(),
        &json!({"input":"[redacted]","model":"example"})
    );
}
