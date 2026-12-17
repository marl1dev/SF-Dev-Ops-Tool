use crate::{database::Database, salesforce::SalesforceService};
use std::{path::PathBuf, sync::Arc};

pub struct AppState {
    pub db: Arc<Database>,
    pub salesforce: Arc<SalesforceService>,
    pub data_dir: PathBuf,
}

impl AppState {
    pub fn new(db: Database, salesforce: SalesforceService, data_dir: PathBuf) -> Self {
        Self {
            db: Arc::new(db),
            salesforce: Arc::new(salesforce),
            data_dir,
        }
    }
}
