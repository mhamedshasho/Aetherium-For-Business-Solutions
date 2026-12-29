use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TrackingMode {
    Bulk,
    Serialized,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductVariant {
    pub variant_id: String,
    pub sku: String,
    pub barcode: Option<String>,
    pub model: String,
    pub color: Option<String>,
    pub capacity: Option<String>,
    pub tracking_mode: TrackingMode,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductDefinition {
    pub product_id: String,
    pub name: String,
    pub category_id: String,
    pub brand: Option<String>,
    pub variants: Vec<ProductVariant>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProductCatalogueValidation {
    pub product_count: usize,
    pub variant_count: usize,
    pub active_product_count: usize,
}

pub fn validate_product_catalogue(products: &[ProductDefinition]) -> Result<ProductCatalogueValidation, String> {
    let mut product_ids = HashSet::new();
    let mut variant_ids = HashSet::new();
    let mut skus = HashSet::new();
    let mut barcodes = HashSet::new();
    let mut variant_count = 0usize;

    for product in products {
        let id = product.product_id.trim();
        if id.is_empty() || product.name.trim().is_empty() || product.category_id.trim().is_empty() {
            return Err("Product ID, name, and category are required".into());
        }
        if !product_ids.insert(id.to_string()) {
            return Err(format!("Duplicate product ID: {}", id));
        }
        if product.variants.is_empty() {
            return Err(format!("Product {} must have at least one variant", id));
        }
        for variant in &product.variants {
            let variant_id = variant.variant_id.trim();
            let sku = variant.sku.trim().to_ascii_uppercase();
            if variant_id.is_empty() || sku.is_empty() || variant.model.trim().is_empty() {
                return Err(format!("Product {} has a variant missing ID, SKU, or model", id));
            }
            if !variant_ids.insert(variant_id.to_string()) {
                return Err(format!("Duplicate variant ID: {}", variant_id));
            }
            if !skus.insert(sku.clone()) {
                return Err(format!("Duplicate SKU: {}", sku));
            }
            if let Some(barcode) = variant.barcode.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
                if !barcodes.insert(barcode.to_string()) {
                    return Err(format!("Duplicate barcode: {}", barcode));
                }
            }
            variant_count += 1;
        }
    }

    Ok(ProductCatalogueValidation {
        product_count: products.len(),
        variant_count,
        active_product_count: products.iter().filter(|p| p.active).count(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProductDefinition {
        ProductDefinition {
            product_id: "P-1".into(),
            name: "Smartphone".into(),
            category_id: "PHONES".into(),
            brand: Some("Example".into()),
            variants: vec![ProductVariant {
                variant_id: "V-1".into(),
                sku: "PHONE-BLK-128".into(),
                barcode: Some("1234567890123".into()),
                model: "Model X".into(),
                color: Some("Black".into()),
                capacity: Some("128 GB".into()),
                tracking_mode: TrackingMode::Serialized,
                active: true,
            }],
            active: true,
        }
    }

    #[test]
    fn validates_catalogue_and_counts_variants() {
        let result = validate_product_catalogue(&[sample()]).unwrap();
        assert_eq!(result.product_count, 1);
        assert_eq!(result.variant_count, 1);
        assert_eq!(result.active_product_count, 1);
    }

    #[test]
    fn rejects_duplicate_product_variant_sku_and_barcode() {
        let p = sample();
        assert!(validate_product_catalogue(&[p.clone(), p]).unwrap_err().contains("Duplicate product"));
        let mut p = sample();
        p.variants.push(p.variants[0].clone());
        p.variants[1].variant_id = "V-2".into();
        assert!(validate_product_catalogue(&[p]).unwrap_err().contains("Duplicate SKU"));
        let mut p = sample();
        p.variants[0].variant_id = "V-2".into();
        p.variants.push(p.variants[0].clone());
        assert!(validate_product_catalogue(&[p]).unwrap_err().contains("Duplicate variant"));
    }

    #[test]
    fn requires_variant_and_product_metadata() {
        let mut p = sample();
        p.variants.clear();
        assert!(validate_product_catalogue(&[p]).is_err());
        let mut p = sample();
        p.name.clear();
        assert!(validate_product_catalogue(&[p]).is_err());
    }
}
