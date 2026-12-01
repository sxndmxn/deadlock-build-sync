use std::fs;
use std::path::Path;

use deadlock_data::{Error, Result};
use syn::visit::{self, Visit};
use syn::{Expr, Signature};

#[derive(Default)]
struct AsyncSyntax {
    found: bool,
}

impl<'ast> Visit<'ast> for AsyncSyntax {
    fn visit_signature(&mut self, signature: &'ast Signature) {
        self.found |= signature.asyncness.is_some();
        visit::visit_signature(self, signature);
    }

    fn visit_expr(&mut self, expression: &'ast Expr) {
        self.found |= matches!(expression, Expr::Async(_) | Expr::Await(_))
            || matches!(expression, Expr::Closure(closure) if closure.asyncness.is_some());
        visit::visit_expr(self, expression);
    }
}

#[test]
fn workspace_sources_use_synchronous_rust() -> Result<()> {
    let mut directories = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("..")];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                directories.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|extension| extension == "rs")
            {
                let file = syn::parse_file(&fs::read_to_string(&path)?).map_err(|error| {
                    Error::new(format!("Cannot parse {}: {error}", path.display()))
                })?;
                let mut syntax = AsyncSyntax::default();
                syntax.visit_file(&file);
                if syntax.found {
                    return Err(Error::new(format!(
                        "Asynchronous code in {}",
                        path.display()
                    )));
                }
            }
        }
    }
    Ok(())
}
