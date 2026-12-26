//! The firmware of most makers, as Windows shows it: classes with methods, in the namespace
//! `root\WMI`. Anyone may see which classes there are. Only an administrator may call them,
//! so everything here except `offers` runs in the helper.
use std::cell::RefCell;
use std::collections::HashMap;
use wmi::{IWbemClassWrapper, Variant, WMIConnection};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Number(u64),
    Bytes(Vec<u8>),
    /// A class of its own, and what is in it.
    Object(&'static str, Vec<(&'static str, Value)>),
}
impl From<u32> for Value {
    fn from(n: u32) -> Self {
        Self::Number(n.into())
    }
}
impl Value {
    pub fn number(&self) -> Option<u64> {
        if let Self::Number(n) = self { Some(*n) } else { None }
    }
}

pub trait Firmware {
    /// What the method leaves in `out`. The parts of an object are named with a dot: `OutData.Data`.
    fn call(&self, class: &str, method: &str, input: &[(&str, Value)], out: &[&str]) -> Result<Vec<Value>, String>;

    /// For the many methods that take a number, or nothing, and give one back.
    fn number(&self, class: &str, method: &str, input: &[(&str, u32)], out: &str) -> Option<u32> {
        let input: Vec<_> = input.iter().map(|(name, n)| (*name, Value::from(*n))).collect();
        self.call(class, method, &input, &[out]).ok()?.first()?.number()?.try_into().ok()
    }
}

/// Whether the firmware of this computer has a class. Needs no rights.
pub fn offers(class: &str) -> bool {
    WMIConnection::with_namespace_path("root\\WMI").is_ok_and(|c| c.get_object(class).is_ok())
}

pub struct Wmi {
    connection: WMIConnection,
    /// Where each class can be called. Looking for it takes longer than the call.
    places: RefCell<HashMap<String, Option<String>>>,
}

fn plain(e: impl std::fmt::Display) -> String {
    format!("The firmware did not answer: {e}")
}

impl Wmi {
    pub fn open() -> Result<Self, String> {
        Ok(Self { connection: WMIConnection::with_namespace_path("root\\WMI").map_err(plain)?, places: RefCell::default() })
    }

    fn place(&self, class: &str) -> Option<String> {
        if let Some(known) = self.places.borrow().get(class) {
            return known.clone();
        }
        let all = self.connection.exec_query(format!("SELECT * FROM {class}")).ok();
        let place = all.and_then(|mut all| all.next()?.ok()?.path().ok());
        self.places.borrow_mut().insert(class.into(), place.clone());
        place
    }

    /// Fits the number to the size the class wants, and refuses one that does not fit.
    fn put(&self, into: &IWbemClassWrapper, name: &str, value: &Value) -> Result<(), String> {
        let value = match value {
            // Nothing is what is there before anything is put in.
            Value::Bytes(b) if b.is_empty() => return Ok(()),
            // Travels as text, which 64 bits want. Smaller ones have to look signed, even if they are not.
            Value::Number(n) => {
                let small = u32::try_from(*n).ok().map(|n| Variant::I4(n as i32));
                return match (into.put_property(name, Variant::UI8(*n)), small) {
                    (Err(_), Some(small)) => into.put_property(name, small).map_err(plain),
                    (done, _) => done.map_err(plain),
                };
            }
            Value::Bytes(b) => Variant::Array(b.iter().map(|b| Variant::UI1(*b)).collect()),
            Value::Object(class, parts) => {
                let object = self.connection.get_object(class).and_then(|c| c.spawn_instance()).map_err(plain)?;
                for (name, part) in parts {
                    self.put(&object, name, part)?;
                }
                Variant::Object(object)
            }
        };
        into.put_property(name, value).map_err(plain)
    }
}

fn read(from: &IWbemClassWrapper, name: &str) -> Result<Value, String> {
    let (name, rest) = name.split_once('.').map_or((name, None), |(a, b)| (a, Some(b)));
    let odd = || format!("The firmware gave an unknown answer for {name}.");
    Ok(match (from.get_property(name).map_err(plain)?, rest) {
        (Variant::Object(object), Some(rest)) => return read(&object, rest),
        (Variant::UI1(n), None) => Value::Number(n.into()),
        (Variant::UI2(n), None) => Value::Number(n.into()),
        (Variant::UI4(n), None) => Value::Number(n.into()),
        (Variant::UI8(n), None) => Value::Number(n),
        (Variant::I4(n), None) => Value::Number(n as u32 as u64),
        (Variant::Bool(b), None) => Value::Number(b.into()),
        (Variant::Array(all), None) => {
            Value::Bytes(all.iter().map(|v| if let Variant::UI1(b) = v { Ok(*b) } else { Err(odd()) }).collect::<Result<_, _>>()?)
        }
        _ => return Err(odd()),
    })
}

impl Firmware for Wmi {
    fn call(&self, class: &str, method: &str, input: &[(&str, Value)], out: &[&str]) -> Result<Vec<Value>, String> {
        let place = self.place(class).ok_or("This computer doesn't offer that.")?;
        let takes = self.connection.get_object(class).and_then(|c| c.get_method(method)).map_err(plain)?;
        let with = match takes {
            Some(class) => {
                let with = class.spawn_instance().map_err(plain)?;
                for (name, value) in input {
                    self.put(&with, name, value)?;
                }
                Some(with)
            }
            None if input.is_empty() => None,
            None => return Err(format!("{method} takes no values on this computer.")),
        };
        let gave = self.connection.exec_method(place, method, with.as_ref()).map_err(plain)?;
        if out.is_empty() {
            return Ok(vec![]);
        }
        let gave = gave.ok_or("The firmware gave no answer.")?;
        out.iter().map(|name| read(&gave, name)).collect()
    }
}

/// Firmware that is only made up, for the tests of each maker.
#[cfg(test)]
pub mod fake {
    use super::*;

    type Answer = Box<dyn Fn(&str, &[(&str, Value)]) -> Option<Vec<Value>>>;
    pub struct Fake {
        pub classes: &'static [&'static str],
        /// Gets `Class.Method`. None is a method that is not there.
        pub answer: Answer,
    }
    impl Fake {
        pub fn new(classes: &'static [&'static str], answer: impl Fn(&str, &[(&str, Value)]) -> Option<Vec<Value>> + 'static) -> Self {
            Self { classes, answer: Box::new(answer) }
        }
    }
    impl Firmware for Fake {
        fn call(&self, class: &str, method: &str, input: &[(&str, Value)], out: &[&str]) -> Result<Vec<Value>, String> {
            if !self.classes.contains(&class) {
                return Err("no such class".into());
            }
            let mut gave = (self.answer)(&format!("{class}.{method}"), input).ok_or("no such method")?;
            gave.truncate(out.len());
            Ok(gave)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With classes every Windows has, of the same types as those of the makers. Nothing is sent anywhere.
    #[test]
    fn values_get_the_types_the_classes_want() {
        let w = Wmi { connection: WMIConnection::with_namespace_path("root\\cimv2").unwrap(), places: RefCell::default() };
        let new = |class: &str| w.connection.get_object(class).unwrap().spawn_instance().unwrap();
        let bytes = Value::Bytes(vec![1, 2, 255]);
        let event = new("Win32_NTLogEvent");
        for (name, value) in [("Data", bytes), ("EventIdentifier", 0x8000_0001u32.into()), ("EventCode", 5u32.into()), ("EventType", 3u32.into())] {
            assert_eq!(w.put(&event, name, &value), Ok(()), "{name}");
            assert_eq!(read(&event, name), Ok(value), "{name}");
        }
        for n in [256, 0x1_0000, u32::MAX] {
            assert!(w.put(&event, "EventType", &n.into()).is_err(), "{n}");
        }
        assert!(w.put(&event, "NotThere", &1u32.into()).is_err());
        assert_eq!(w.put(&event, "InsertionStrings", &Value::Bytes(vec![])), Ok(()));

        let system = new("Win32_OperatingSystem");
        for n in [0x40Bu64, 0xFFFF_FFFE, 0x12_3456_789A] {
            w.put(&system, "FreePhysicalMemory", &Value::Number(n)).unwrap();
            assert_eq!(read(&system, "FreePhysicalMemory"), Ok(Value::Number(n)));
        }

        let takes = w.connection.get_object("Win32_Process").unwrap().get_method("Create").unwrap().unwrap().spawn_instance().unwrap();
        w.put(&takes, "ProcessStartupInformation", &Value::Object("Win32_ProcessStartup", vec![("X", 7u32.into())])).unwrap();
        assert_eq!(read(&takes, "ProcessStartupInformation.X"), Ok(Value::Number(7)));
        assert!(!offers("NoSuchClassAnywhere"));
    }
}
