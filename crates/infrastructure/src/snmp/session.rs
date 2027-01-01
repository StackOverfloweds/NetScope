use std::{net::SocketAddr, time::Duration};

use netscope_application::ports::{SnmpAuth, SnmpCipher, SnmpCredential};
use snmp2::{
    AsyncSession, Error, Oid, Value, Version,
    v3::{Auth, AuthProtocol, Cipher, KeyExtension, Security},
};
use tokio::time::timeout;

const ANSWER_WITHIN: Duration = Duration::from_secs(2);
const TRIES: usize = 2;
const ROWS_PER_REQUEST: u32 = 25;
/// Protects against agents that never end a table.
const MOST_ROWS: usize = 20_000;
const NO_SUCH_NAME: u32 = 2;

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    NoAnswer,
    Refused(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Data {
    Number(i64),
    Bytes(Vec<u8>),
    Address([u8; 4]),
}

/// The index of a row (the part of the OID after the column) and its value.
pub type Row = (Vec<u64>, Data);

pub struct Session(AsyncSession);

fn refused(error: &Error) -> Failure {
    match error {
        Error::AuthFailure(_) => Failure::Refused("The user name or password was refused".into()),
        Error::Receive | Error::Send => Failure::NoAnswer,
        other => Failure::Refused(format!("The answer could not be understood: {other}")),
    }
}

fn data(value: &Value<'_>) -> Option<Data> {
    Some(match value {
        Value::Integer(number) => Data::Number(*number),
        Value::Counter32(number) | Value::Unsigned32(number) | Value::Timeticks(number) => {
            Data::Number((*number).into())
        }
        Value::OctetString(bytes) => Data::Bytes(bytes.to_vec()),
        Value::IpAddress(ip) => Data::Address(*ip),
        _ => return None,
    })
}

fn oid(parts: &[u64]) -> Result<Oid<'static>, Failure> {
    Oid::from(parts).map_err(|_| Failure::Refused("The device sent an invalid identifier".into()))
}

impl Session {
    pub async fn open(address: SocketAddr, credential: &SnmpCredential) -> Result<Self, Failure> {
        let first_id = i32::from(std::process::id() as u16);
        let opened = match credential {
            SnmpCredential::V1 { community } => {
                AsyncSession::new_v1(address, community.as_bytes(), first_id).await
            }
            SnmpCredential::V2c { community } => {
                AsyncSession::new_v2c(address, community.as_bytes(), first_id).await
            }
            SnmpCredential::V3 { .. } => AsyncSession::new_v3(address, first_id, security(credential)).await,
        };
        let mut session = opened.map_err(|_| Failure::NoAnswer)?;
        // Late answers to a repeated request are skipped.
        session.set_max_skipped_responses(8);
        if matches!(credential, SnmpCredential::V3 { .. }) {
            let mut ready = false;
            for _ in 0..TRIES {
                if let Ok(result) = timeout(ANSWER_WITHIN, session.init()).await {
                    result.map_err(|error| refused(&error))?;
                    ready = true;
                    break;
                }
            }
            if !ready {
                return Err(Failure::NoAnswer);
            }
        }
        Ok(Self(session))
    }

    /// Single values. Missing ones are left out.
    pub async fn get(&mut self, parts: &[u64]) -> Result<Option<Data>, Failure> {
        let wanted = oid(parts)?;
        for _ in 0..=TRIES {
            match timeout(ANSWER_WITHIN, self.0.get(&wanted)).await {
                Ok(Ok(mut answer)) => {
                    return Ok(answer.varbinds.next().and_then(|(_, value)| data(&value)));
                }
                // The first v3 exchange also synchronises the clocks.
                Ok(Err(Error::AuthUpdated)) | Err(_) => {}
                Ok(Err(error)) => return Err(refused(&error)),
            }
        }
        Err(Failure::NoAnswer)
    }

    /// All rows of one column.
    pub async fn walk(&mut self, column: &[u64]) -> Result<Vec<Row>, Failure> {
        let mut rows: Vec<Row> = vec![];
        let mut last = column.to_vec();
        while rows.len() < MOST_ROWS {
            let Some(batch) = self.next_rows(&last).await? else { break };
            let mut advanced = false;
            for (name, value) in batch {
                // Stops at the next column, and at agents that go in circles.
                let Some(index) = name.strip_prefix(column) else { return Ok(rows) };
                if name <= last {
                    return Ok(rows);
                }
                if let Some(value) = value {
                    rows.push((index.to_vec(), value));
                }
                last = name;
                advanced = true;
            }
            if !advanced {
                break;
            }
        }
        Ok(rows)
    }

    async fn next_rows(&mut self, after: &[u64]) -> Result<Option<Vec<(Vec<u64>, Option<Data>)>>, Failure> {
        let after = oid(after)?;
        for _ in 0..=TRIES {
            let request = async {
                if self.0.version() == Version::V1 {
                    self.0.getnext(&after).await
                } else {
                    self.0.getbulk(&[&after], 0, ROWS_PER_REQUEST).await
                }
            };
            match timeout(ANSWER_WITHIN, request).await {
                Ok(Ok(answer)) if answer.error_status == NO_SUCH_NAME => return Ok(None),
                Ok(Ok(answer)) => {
                    return Ok(Some(
                        answer
                            .varbinds
                            .take_while(|(_, value)| !matches!(value, Value::EndOfMibView))
                            .filter_map(|(name, value)| Some((name.iter()?.collect(), data(&value))))
                            .collect(),
                    ));
                }
                Ok(Err(Error::AuthUpdated)) | Err(_) => {}
                Ok(Err(error)) => return Err(refused(&error)),
            }
        }
        Err(Failure::NoAnswer)
    }
}

fn security(credential: &SnmpCredential) -> Security {
    let SnmpCredential::V3 { username, auth, auth_password, cipher, cipher_password } = credential else {
        return Security::new(b"", b"");
    };
    let protocol = match auth {
        Some(SnmpAuth::Md5) => AuthProtocol::Md5,
        Some(SnmpAuth::Sha256) => AuthProtocol::Sha256,
        Some(SnmpAuth::Sha512) => AuthProtocol::Sha512,
        Some(SnmpAuth::Sha1) | None => AuthProtocol::Sha1,
    };
    let level = match (auth, cipher) {
        (None, _) => Auth::NoAuthNoPriv,
        (Some(_), None) => Auth::AuthNoPriv,
        (Some(_), Some(cipher)) => Auth::AuthPriv {
            cipher: match cipher {
                SnmpCipher::Aes128 => Cipher::Aes128,
                SnmpCipher::Aes256 => Cipher::Aes256,
                SnmpCipher::Des => Cipher::Des,
            },
            privacy_password: cipher_password.as_bytes().to_vec(),
        },
    };
    Security::new(username.as_bytes(), auth_password.as_bytes())
        .with_auth_protocol(protocol)
        .with_auth(level)
        // What Cisco and net-snmp use for AES-256.
        .with_key_extension_method(KeyExtension::Reeder)
}
