use crate::error::Result;
use keyring::Entry;
use serde::{Deserialize, Serialize};

const SERVICE_NAME: &str = "com.relay.salesforce.devops.tokens";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrgCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
}

pub fn save(org_id: &str, credentials: &OrgCredentials) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, org_id)?;
    entry.set_password(&serde_json::to_string(credentials)?)?;
    Ok(())
}

pub fn load(org_id: &str) -> Result<OrgCredentials> {
    let entry = Entry::new(SERVICE_NAME, org_id)?;
    let value = entry.get_password().map_err(|error| match error {
        keyring::Error::NoEntry => crate::error::AppError::Validation(
            "No stored credentials. Reconnect this Salesforce org.".into(),
        ),
        other => other.into(),
    })?;
    Ok(serde_json::from_str(&value)?)
}

pub fn delete(org_id: &str) -> Result<()> {
    let entry = Entry::new(SERVICE_NAME, org_id)?;
    match entry.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(error.into()),
    }
}
