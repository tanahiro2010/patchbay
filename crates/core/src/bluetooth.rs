use std::collections::HashMap;

use device_switcher_types::{Device, Direction, address_from_audio_uid};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Connect(Direction),
    Disconnect,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Request {
    id: u64,
    pub action: Action,
}

impl Request {
    pub fn timeout(self) -> String {
        match self.action {
            Action::Connect(direction) => {
                format!(
                    "macOS did not expose the Bluetooth {} route",
                    direction.label()
                )
            }
            Action::Disconnect => "macOS still reports a Bluetooth audio route".to_owned(),
        }
    }
}

pub(crate) enum Status<'a> {
    Idle,
    Pending(Action),
    Failed(Action, &'a str),
}

struct Operation {
    request: Request,
    error: Option<String>,
}

#[derive(Default)]
pub(crate) struct Connections {
    next_id: u64,
    operations: HashMap<String, Operation>,
}

impl Connections {
    pub(crate) fn start(&mut self, address: String, action: Action) -> Option<Request> {
        if self
            .operations
            .get(&address)
            .is_some_and(|operation| operation.error.is_none())
        {
            return None;
        }
        self.next_id += 1;
        let request = Request {
            id: self.next_id,
            action,
        };
        self.operations.insert(
            address,
            Operation {
                request,
                error: None,
            },
        );
        Some(request)
    }

    pub(crate) fn fail(&mut self, address: &str, request: Request, error: String) -> bool {
        let Some(operation) = self
            .operations
            .get_mut(address)
            .filter(|operation| operation.request == request && operation.error.is_none())
        else {
            return false;
        };
        operation.error = Some(error);
        true
    }

    pub(crate) fn observe(&mut self, devices: &[Device]) -> bool {
        let previous_count = self.operations.len();
        self.operations.retain(|address, operation| {
            let attached = |direction: Option<Direction>| {
                devices.iter().any(|device| {
                    device.available
                        && direction.is_none_or(|direction| device.direction == direction)
                        && address_from_audio_uid(&device.uid).as_ref() == Some(address)
                })
            };
            match operation.request.action {
                Action::Connect(direction) => !attached(Some(direction)),
                Action::Disconnect => attached(None),
            }
        });
        self.operations.len() != previous_count
    }

    pub(crate) fn status(&self, device: &Device) -> Status<'_> {
        let Some(operation) =
            address_from_audio_uid(&device.uid).and_then(|address| self.operations.get(&address))
        else {
            return Status::Idle;
        };
        let Some(error) = &operation.error else {
            return Status::Pending(operation.request.action);
        };
        match operation.request.action {
            Action::Connect(_) if !device.available => {
                Status::Failed(operation.request.action, error)
            }
            Action::Disconnect if device.available => {
                Status::Failed(operation.request.action, error)
            }
            _ => Status::Idle,
        }
    }

    pub(crate) fn clear_failures(&mut self) {
        self.operations
            .retain(|_, operation| operation.error.is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDRESS: &str = "08-00-27-10-20-30";

    fn route(direction: Direction, available: bool) -> Device {
        Device {
            id: 1,
            uid: format!("Bluetooth:{ADDRESS}"),
            name: "Headphones".to_owned(),
            direction,
            active: false,
            available,
            can_be_default: available,
            bluetooth: true,
            built_in: false,
            supports_stereo_hfp: false,
        }
    }

    #[test]
    fn connect_waits_for_the_requested_direction_and_ignores_stale_results() {
        let mut connections = Connections::default();
        let first = connections
            .start(ADDRESS.into(), Action::Connect(Direction::Output))
            .unwrap();
        assert!(!connections.observe(&[route(Direction::Input, true)]));
        assert!(matches!(
            connections.status(&route(Direction::Output, false)),
            Status::Pending(Action::Connect(Direction::Output))
        ));
        assert!(connections.observe(&[route(Direction::Output, true)]));
        let next = connections
            .start(ADDRESS.into(), Action::Disconnect)
            .unwrap();
        assert!(!connections.fail(ADDRESS, first, first.timeout()));
        assert!(connections.fail(ADDRESS, next, next.timeout()));
        assert!(matches!(
            connections.status(&route(Direction::Output, true)),
            Status::Failed(Action::Disconnect, _)
        ));
        assert!(!connections.observe(&[route(Direction::Input, true)]));
        assert!(connections.observe(&[]));
    }

    #[test]
    fn pending_operation_is_visible_on_every_route_of_its_address() {
        for action in [Action::Connect(Direction::Input), Action::Disconnect] {
            let mut connections = Connections::default();
            connections.start(ADDRESS.into(), action).unwrap();
            for direction in [Direction::Input, Direction::Output] {
                for available in [false, true] {
                    assert!(
                        matches!(connections.status(&route(direction, available)), Status::Pending(pending) if pending == action)
                    );
                }
            }
            let other = Device {
                uid: "08-00-27-10-20-31:output".into(),
                ..route(Direction::Output, true)
            };
            assert!(matches!(connections.status(&other), Status::Idle));
        }
    }

    #[test]
    fn failed_connect_is_visible_and_can_be_attempted_again() {
        let mut connections = Connections::default();
        let request = connections
            .start(ADDRESS.into(), Action::Connect(Direction::Input))
            .unwrap();
        assert!(
            connections
                .start(ADDRESS.into(), Action::Connect(Direction::Input))
                .is_none()
        );
        assert!(connections.fail(ADDRESS, request, request.timeout()));
        assert!(matches!(
            connections.status(&route(Direction::Input, false)),
            Status::Failed(Action::Connect(Direction::Input), _)
        ));
        assert!(matches!(
            connections.status(&route(Direction::Output, false)),
            Status::Failed(Action::Connect(Direction::Input), _)
        ));
        assert!(
            connections
                .start(ADDRESS.into(), Action::Connect(Direction::Input))
                .is_some()
        );
    }
}
