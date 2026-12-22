use draction_events::{Envelope, EventBus};
use serde_json::json;

#[test]
fn test_event_buffering_and_replay() {
    let bus = EventBus::new(10);

    // Emit some events
    for i in 0..5 {
        bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "TEST_EVENT",
                "eventId": format!("evt_{}", i),
                "data": i,
            }),
        });
    }

    // Get all buffered events
    let all = bus.get_all_buffered();
    assert_eq!(all.len(), 5);

    // Get events since evt_2 (should return evt_3 and evt_4)
    let since = bus.get_events_since("evt_2").unwrap();
    assert_eq!(since.len(), 2);
    assert_eq!(since[0].payload["eventId"], "evt_3");
    assert_eq!(since[1].payload["eventId"], "evt_4");

    // Get events since evt_4 (should return empty)
    let since = bus.get_events_since("evt_4").unwrap();
    assert_eq!(since.len(), 0);

    // Get events since non-existent event (should return None)
    let since = bus.get_events_since("evt_nonexistent");
    assert!(since.is_none());
}

#[test]
fn test_buffer_capacity_limit() {
    let bus = EventBus::new(3);

    // Emit more events than capacity
    for i in 0..5 {
        bus.emit(Envelope {
            channel: "events".to_string(),
            payload: json!({
                "type": "TEST_EVENT",
                "eventId": format!("evt_{}", i),
            }),
        });
    }

    // Should only have last 3 events in buffer
    let all = bus.get_all_buffered();
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].payload["eventId"], "evt_2");
    assert_eq!(all[2].payload["eventId"], "evt_4");
}

#[tokio::test]
async fn test_subscription_still_works() {
    let bus = EventBus::new(10);
    let mut rx = bus.subscribe();

    // Emit an event
    bus.emit(Envelope {
        channel: "events".to_string(),
        payload: json!({
            "type": "TEST_EVENT",
            "eventId": "evt_1",
        }),
    });

    // Should receive it
    let received = rx.recv().await.unwrap();
    assert_eq!(received.payload["eventId"], "evt_1");
}