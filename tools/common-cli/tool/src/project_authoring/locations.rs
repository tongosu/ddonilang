use super::{AuthoringDefinition, AuthoringNavigationLocation, AuthoringReference};

pub(super) fn definition_location(definition: &AuthoringDefinition) -> AuthoringNavigationLocation {
    AuthoringNavigationLocation {
        path: definition.path.clone(),
        range: definition.range.clone(),
        name: definition.name.clone(),
        kind: definition.kind.to_string(),
        declaration: true,
        write: false,
    }
}

pub(super) fn reference_location(reference: &AuthoringReference) -> AuthoringNavigationLocation {
    AuthoringNavigationLocation {
        path: reference.path.clone(),
        range: reference.range.clone(),
        name: reference.name.clone(),
        kind: reference.resolution.to_string(),
        declaration: false,
        write: reference.write,
    }
}
