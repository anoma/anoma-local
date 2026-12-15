///Module containing a contract's types and functions.
/**

```solidity
library IP256Account {
    struct ExternalIdentity { PublicKey ownerKey; bytes32 nullifierKeyCommitment; GrumpkinPoint discoveryKey; GrumpkinPoint encryptionKey; }
    struct GrumpkinPoint { uint256 x; uint256 y; }
    struct PublicKey { bytes32 x; bytes32 y; }
}
```*/
#[allow(
    non_camel_case_types,
    non_snake_case,
    clippy::pub_underscore_fields,
    clippy::style,
    clippy::empty_structs_with_brackets
)]
pub mod IP256Account {
    use super::*;
    use alloy::sol_types as alloy_sol_types;
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**```solidity
struct ExternalIdentity { PublicKey ownerKey; bytes32 nullifierKeyCommitment; GrumpkinPoint discoveryKey; GrumpkinPoint encryptionKey; }
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct ExternalIdentity {
        #[allow(missing_docs)]
        pub ownerKey: <PublicKey as alloy::sol_types::SolType>::RustType,
        #[allow(missing_docs)]
        pub nullifierKeyCommitment: alloy::sol_types::private::FixedBytes<32>,
        #[allow(missing_docs)]
        pub discoveryKey: <GrumpkinPoint as alloy::sol_types::SolType>::RustType,
        #[allow(missing_docs)]
        pub encryptionKey: <GrumpkinPoint as alloy::sol_types::SolType>::RustType,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        #[doc(hidden)]
        #[allow(dead_code)]
        type UnderlyingSolTuple<'a> = (
            PublicKey,
            alloy::sol_types::sol_data::FixedBytes<32>,
            GrumpkinPoint,
            GrumpkinPoint,
        );
        #[doc(hidden)]
        type UnderlyingRustTuple<'a> = (
            <PublicKey as alloy::sol_types::SolType>::RustType,
            alloy::sol_types::private::FixedBytes<32>,
            <GrumpkinPoint as alloy::sol_types::SolType>::RustType,
            <GrumpkinPoint as alloy::sol_types::SolType>::RustType,
        );
        #[cfg(test)]
        #[allow(dead_code, unreachable_patterns)]
        fn _type_assertion(
            _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
        ) {
            match _t {
                alloy_sol_types::private::AssertTypeEq::<
                    <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                >(_) => {}
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<ExternalIdentity> for UnderlyingRustTuple<'_> {
            fn from(value: ExternalIdentity) -> Self {
                (
                    value.ownerKey,
                    value.nullifierKeyCommitment,
                    value.discoveryKey,
                    value.encryptionKey,
                )
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<UnderlyingRustTuple<'_>> for ExternalIdentity {
            fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                Self {
                    ownerKey: tuple.0,
                    nullifierKeyCommitment: tuple.1,
                    discoveryKey: tuple.2,
                    encryptionKey: tuple.3,
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolValue for ExternalIdentity {
            type SolType = Self;
        }
        #[automatically_derived]
        impl alloy_sol_types::private::SolTypeValue<Self> for ExternalIdentity {
            #[inline]
            fn stv_to_tokens(&self) -> <Self as alloy_sol_types::SolType>::Token<'_> {
                (
                    <PublicKey as alloy_sol_types::SolType>::tokenize(&self.ownerKey),
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::tokenize(
                        &self.nullifierKeyCommitment,
                    ),
                    <GrumpkinPoint as alloy_sol_types::SolType>::tokenize(
                        &self.discoveryKey,
                    ),
                    <GrumpkinPoint as alloy_sol_types::SolType>::tokenize(
                        &self.encryptionKey,
                    ),
                )
            }
            #[inline]
            fn stv_abi_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encoded_size(&tuple)
            }
            #[inline]
            fn stv_eip712_data_word(&self) -> alloy_sol_types::Word {
                <Self as alloy_sol_types::SolStruct>::eip712_hash_struct(self)
            }
            #[inline]
            fn stv_abi_encode_packed_to(
                &self,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encode_packed_to(&tuple, out)
            }
            #[inline]
            fn stv_abi_packed_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_packed_encoded_size(&tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolType for ExternalIdentity {
            type RustType = Self;
            type Token<'a> = <UnderlyingSolTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SOL_NAME: &'static str = <Self as alloy_sol_types::SolStruct>::NAME;
            const ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::ENCODED_SIZE;
            const PACKED_ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE;
            #[inline]
            fn valid_token(token: &Self::Token<'_>) -> bool {
                <UnderlyingSolTuple<'_> as alloy_sol_types::SolType>::valid_token(token)
            }
            #[inline]
            fn detokenize(token: Self::Token<'_>) -> Self::RustType {
                let tuple = <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::detokenize(token);
                <Self as ::core::convert::From<UnderlyingRustTuple<'_>>>::from(tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolStruct for ExternalIdentity {
            const NAME: &'static str = "ExternalIdentity";
            #[inline]
            fn eip712_root_type() -> alloy_sol_types::private::Cow<'static, str> {
                alloy_sol_types::private::Cow::Borrowed(
                    "ExternalIdentity(PublicKey ownerKey,bytes32 nullifierKeyCommitment,GrumpkinPoint discoveryKey,GrumpkinPoint encryptionKey)",
                )
            }
            #[inline]
            fn eip712_components() -> alloy_sol_types::private::Vec<
                alloy_sol_types::private::Cow<'static, str>,
            > {
                let mut components = alloy_sol_types::private::Vec::with_capacity(3);
                components
                    .push(<PublicKey as alloy_sol_types::SolStruct>::eip712_root_type());
                components
                    .extend(
                        <PublicKey as alloy_sol_types::SolStruct>::eip712_components(),
                    );
                components
                    .push(
                        <GrumpkinPoint as alloy_sol_types::SolStruct>::eip712_root_type(),
                    );
                components
                    .extend(
                        <GrumpkinPoint as alloy_sol_types::SolStruct>::eip712_components(),
                    );
                components
                    .push(
                        <GrumpkinPoint as alloy_sol_types::SolStruct>::eip712_root_type(),
                    );
                components
                    .extend(
                        <GrumpkinPoint as alloy_sol_types::SolStruct>::eip712_components(),
                    );
                components
            }
            #[inline]
            fn eip712_encode_data(&self) -> alloy_sol_types::private::Vec<u8> {
                [
                    <PublicKey as alloy_sol_types::SolType>::eip712_data_word(
                            &self.ownerKey,
                        )
                        .0,
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::eip712_data_word(
                            &self.nullifierKeyCommitment,
                        )
                        .0,
                    <GrumpkinPoint as alloy_sol_types::SolType>::eip712_data_word(
                            &self.discoveryKey,
                        )
                        .0,
                    <GrumpkinPoint as alloy_sol_types::SolType>::eip712_data_word(
                            &self.encryptionKey,
                        )
                        .0,
                ]
                    .concat()
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::EventTopic for ExternalIdentity {
            #[inline]
            fn topic_preimage_length(rust: &Self::RustType) -> usize {
                0usize
                    + <PublicKey as alloy_sol_types::EventTopic>::topic_preimage_length(
                        &rust.ownerKey,
                    )
                    + <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::EventTopic>::topic_preimage_length(
                        &rust.nullifierKeyCommitment,
                    )
                    + <GrumpkinPoint as alloy_sol_types::EventTopic>::topic_preimage_length(
                        &rust.discoveryKey,
                    )
                    + <GrumpkinPoint as alloy_sol_types::EventTopic>::topic_preimage_length(
                        &rust.encryptionKey,
                    )
            }
            #[inline]
            fn encode_topic_preimage(
                rust: &Self::RustType,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                out.reserve(
                    <Self as alloy_sol_types::EventTopic>::topic_preimage_length(rust),
                );
                <PublicKey as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    &rust.ownerKey,
                    out,
                );
                <alloy::sol_types::sol_data::FixedBytes<
                    32,
                > as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    &rust.nullifierKeyCommitment,
                    out,
                );
                <GrumpkinPoint as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    &rust.discoveryKey,
                    out,
                );
                <GrumpkinPoint as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    &rust.encryptionKey,
                    out,
                );
            }
            #[inline]
            fn encode_topic(
                rust: &Self::RustType,
            ) -> alloy_sol_types::abi::token::WordToken {
                let mut out = alloy_sol_types::private::Vec::new();
                <Self as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    rust,
                    &mut out,
                );
                alloy_sol_types::abi::token::WordToken(
                    alloy_sol_types::private::keccak256(out),
                )
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**```solidity
struct GrumpkinPoint { uint256 x; uint256 y; }
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct GrumpkinPoint {
        #[allow(missing_docs)]
        pub x: alloy::sol_types::private::primitives::aliases::U256,
        #[allow(missing_docs)]
        pub y: alloy::sol_types::private::primitives::aliases::U256,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        #[doc(hidden)]
        #[allow(dead_code)]
        type UnderlyingSolTuple<'a> = (
            alloy::sol_types::sol_data::Uint<256>,
            alloy::sol_types::sol_data::Uint<256>,
        );
        #[doc(hidden)]
        type UnderlyingRustTuple<'a> = (
            alloy::sol_types::private::primitives::aliases::U256,
            alloy::sol_types::private::primitives::aliases::U256,
        );
        #[cfg(test)]
        #[allow(dead_code, unreachable_patterns)]
        fn _type_assertion(
            _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
        ) {
            match _t {
                alloy_sol_types::private::AssertTypeEq::<
                    <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                >(_) => {}
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<GrumpkinPoint> for UnderlyingRustTuple<'_> {
            fn from(value: GrumpkinPoint) -> Self {
                (value.x, value.y)
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<UnderlyingRustTuple<'_>> for GrumpkinPoint {
            fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                Self { x: tuple.0, y: tuple.1 }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolValue for GrumpkinPoint {
            type SolType = Self;
        }
        #[automatically_derived]
        impl alloy_sol_types::private::SolTypeValue<Self> for GrumpkinPoint {
            #[inline]
            fn stv_to_tokens(&self) -> <Self as alloy_sol_types::SolType>::Token<'_> {
                (
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::tokenize(&self.x),
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::tokenize(&self.y),
                )
            }
            #[inline]
            fn stv_abi_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encoded_size(&tuple)
            }
            #[inline]
            fn stv_eip712_data_word(&self) -> alloy_sol_types::Word {
                <Self as alloy_sol_types::SolStruct>::eip712_hash_struct(self)
            }
            #[inline]
            fn stv_abi_encode_packed_to(
                &self,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encode_packed_to(&tuple, out)
            }
            #[inline]
            fn stv_abi_packed_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_packed_encoded_size(&tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolType for GrumpkinPoint {
            type RustType = Self;
            type Token<'a> = <UnderlyingSolTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SOL_NAME: &'static str = <Self as alloy_sol_types::SolStruct>::NAME;
            const ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::ENCODED_SIZE;
            const PACKED_ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE;
            #[inline]
            fn valid_token(token: &Self::Token<'_>) -> bool {
                <UnderlyingSolTuple<'_> as alloy_sol_types::SolType>::valid_token(token)
            }
            #[inline]
            fn detokenize(token: Self::Token<'_>) -> Self::RustType {
                let tuple = <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::detokenize(token);
                <Self as ::core::convert::From<UnderlyingRustTuple<'_>>>::from(tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolStruct for GrumpkinPoint {
            const NAME: &'static str = "GrumpkinPoint";
            #[inline]
            fn eip712_root_type() -> alloy_sol_types::private::Cow<'static, str> {
                alloy_sol_types::private::Cow::Borrowed(
                    "GrumpkinPoint(uint256 x,uint256 y)",
                )
            }
            #[inline]
            fn eip712_components() -> alloy_sol_types::private::Vec<
                alloy_sol_types::private::Cow<'static, str>,
            > {
                alloy_sol_types::private::Vec::new()
            }
            #[inline]
            fn eip712_encode_type() -> alloy_sol_types::private::Cow<'static, str> {
                <Self as alloy_sol_types::SolStruct>::eip712_root_type()
            }
            #[inline]
            fn eip712_encode_data(&self) -> alloy_sol_types::private::Vec<u8> {
                [
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::eip712_data_word(&self.x)
                        .0,
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::eip712_data_word(&self.y)
                        .0,
                ]
                    .concat()
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::EventTopic for GrumpkinPoint {
            #[inline]
            fn topic_preimage_length(rust: &Self::RustType) -> usize {
                0usize
                    + <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::EventTopic>::topic_preimage_length(&rust.x)
                    + <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::EventTopic>::topic_preimage_length(&rust.y)
            }
            #[inline]
            fn encode_topic_preimage(
                rust: &Self::RustType,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                out.reserve(
                    <Self as alloy_sol_types::EventTopic>::topic_preimage_length(rust),
                );
                <alloy::sol_types::sol_data::Uint<
                    256,
                > as alloy_sol_types::EventTopic>::encode_topic_preimage(&rust.x, out);
                <alloy::sol_types::sol_data::Uint<
                    256,
                > as alloy_sol_types::EventTopic>::encode_topic_preimage(&rust.y, out);
            }
            #[inline]
            fn encode_topic(
                rust: &Self::RustType,
            ) -> alloy_sol_types::abi::token::WordToken {
                let mut out = alloy_sol_types::private::Vec::new();
                <Self as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    rust,
                    &mut out,
                );
                alloy_sol_types::abi::token::WordToken(
                    alloy_sol_types::private::keccak256(out),
                )
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**```solidity
struct PublicKey { bytes32 x; bytes32 y; }
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct PublicKey {
        #[allow(missing_docs)]
        pub x: alloy::sol_types::private::FixedBytes<32>,
        #[allow(missing_docs)]
        pub y: alloy::sol_types::private::FixedBytes<32>,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        #[doc(hidden)]
        #[allow(dead_code)]
        type UnderlyingSolTuple<'a> = (
            alloy::sol_types::sol_data::FixedBytes<32>,
            alloy::sol_types::sol_data::FixedBytes<32>,
        );
        #[doc(hidden)]
        type UnderlyingRustTuple<'a> = (
            alloy::sol_types::private::FixedBytes<32>,
            alloy::sol_types::private::FixedBytes<32>,
        );
        #[cfg(test)]
        #[allow(dead_code, unreachable_patterns)]
        fn _type_assertion(
            _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
        ) {
            match _t {
                alloy_sol_types::private::AssertTypeEq::<
                    <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                >(_) => {}
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<PublicKey> for UnderlyingRustTuple<'_> {
            fn from(value: PublicKey) -> Self {
                (value.x, value.y)
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<UnderlyingRustTuple<'_>> for PublicKey {
            fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                Self { x: tuple.0, y: tuple.1 }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolValue for PublicKey {
            type SolType = Self;
        }
        #[automatically_derived]
        impl alloy_sol_types::private::SolTypeValue<Self> for PublicKey {
            #[inline]
            fn stv_to_tokens(&self) -> <Self as alloy_sol_types::SolType>::Token<'_> {
                (
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::tokenize(&self.x),
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::tokenize(&self.y),
                )
            }
            #[inline]
            fn stv_abi_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encoded_size(&tuple)
            }
            #[inline]
            fn stv_eip712_data_word(&self) -> alloy_sol_types::Word {
                <Self as alloy_sol_types::SolStruct>::eip712_hash_struct(self)
            }
            #[inline]
            fn stv_abi_encode_packed_to(
                &self,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_encode_packed_to(&tuple, out)
            }
            #[inline]
            fn stv_abi_packed_encoded_size(&self) -> usize {
                if let Some(size) = <Self as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE {
                    return size;
                }
                let tuple = <UnderlyingRustTuple<
                    '_,
                > as ::core::convert::From<Self>>::from(self.clone());
                <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_packed_encoded_size(&tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolType for PublicKey {
            type RustType = Self;
            type Token<'a> = <UnderlyingSolTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SOL_NAME: &'static str = <Self as alloy_sol_types::SolStruct>::NAME;
            const ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::ENCODED_SIZE;
            const PACKED_ENCODED_SIZE: Option<usize> = <UnderlyingSolTuple<
                '_,
            > as alloy_sol_types::SolType>::PACKED_ENCODED_SIZE;
            #[inline]
            fn valid_token(token: &Self::Token<'_>) -> bool {
                <UnderlyingSolTuple<'_> as alloy_sol_types::SolType>::valid_token(token)
            }
            #[inline]
            fn detokenize(token: Self::Token<'_>) -> Self::RustType {
                let tuple = <UnderlyingSolTuple<
                    '_,
                > as alloy_sol_types::SolType>::detokenize(token);
                <Self as ::core::convert::From<UnderlyingRustTuple<'_>>>::from(tuple)
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolStruct for PublicKey {
            const NAME: &'static str = "PublicKey";
            #[inline]
            fn eip712_root_type() -> alloy_sol_types::private::Cow<'static, str> {
                alloy_sol_types::private::Cow::Borrowed("PublicKey(bytes32 x,bytes32 y)")
            }
            #[inline]
            fn eip712_components() -> alloy_sol_types::private::Vec<
                alloy_sol_types::private::Cow<'static, str>,
            > {
                alloy_sol_types::private::Vec::new()
            }
            #[inline]
            fn eip712_encode_type() -> alloy_sol_types::private::Cow<'static, str> {
                <Self as alloy_sol_types::SolStruct>::eip712_root_type()
            }
            #[inline]
            fn eip712_encode_data(&self) -> alloy_sol_types::private::Vec<u8> {
                [
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::eip712_data_word(&self.x)
                        .0,
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::eip712_data_word(&self.y)
                        .0,
                ]
                    .concat()
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::EventTopic for PublicKey {
            #[inline]
            fn topic_preimage_length(rust: &Self::RustType) -> usize {
                0usize
                    + <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::EventTopic>::topic_preimage_length(&rust.x)
                    + <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::EventTopic>::topic_preimage_length(&rust.y)
            }
            #[inline]
            fn encode_topic_preimage(
                rust: &Self::RustType,
                out: &mut alloy_sol_types::private::Vec<u8>,
            ) {
                out.reserve(
                    <Self as alloy_sol_types::EventTopic>::topic_preimage_length(rust),
                );
                <alloy::sol_types::sol_data::FixedBytes<
                    32,
                > as alloy_sol_types::EventTopic>::encode_topic_preimage(&rust.x, out);
                <alloy::sol_types::sol_data::FixedBytes<
                    32,
                > as alloy_sol_types::EventTopic>::encode_topic_preimage(&rust.y, out);
            }
            #[inline]
            fn encode_topic(
                rust: &Self::RustType,
            ) -> alloy_sol_types::abi::token::WordToken {
                let mut out = alloy_sol_types::private::Vec::new();
                <Self as alloy_sol_types::EventTopic>::encode_topic_preimage(
                    rust,
                    &mut out,
                );
                alloy_sol_types::abi::token::WordToken(
                    alloy_sol_types::private::keccak256(out),
                )
            }
        }
    };
    use alloy::contract as alloy_contract;
    /**Creates a new wrapper around an on-chain [`IP256Account`](self) contract instance.

See the [wrapper's documentation](`IP256AccountInstance`) for more details.*/
    #[inline]
    pub const fn new<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    >(
        address: alloy_sol_types::private::Address,
        __provider: P,
    ) -> IP256AccountInstance<P, N> {
        IP256AccountInstance::<P, N>::new(address, __provider)
    }
    /**A [`IP256Account`](self) instance.

Contains type-safe methods for interacting with an on-chain instance of the
[`IP256Account`](self) contract located at a given `address`, using a given
provider `P`.

If the contract bytecode is available (see the [`sol!`](alloy_sol_types::sol!)
documentation on how to provide it), the `deploy` and `deploy_builder` methods can
be used to deploy a new instance of the contract.

See the [module-level documentation](self) for all the available methods.*/
    #[derive(Clone)]
    pub struct IP256AccountInstance<P, N = alloy_contract::private::Ethereum> {
        address: alloy_sol_types::private::Address,
        provider: P,
        _network: ::core::marker::PhantomData<N>,
    }
    #[automatically_derived]
    impl<P, N> ::core::fmt::Debug for IP256AccountInstance<P, N> {
        #[inline]
        fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            f.debug_tuple("IP256AccountInstance").field(&self.address).finish()
        }
    }
    /// Instantiation and getters/setters.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > IP256AccountInstance<P, N> {
        /**Creates a new wrapper around an on-chain [`IP256Account`](self) contract instance.

See the [wrapper's documentation](`IP256AccountInstance`) for more details.*/
        #[inline]
        pub const fn new(
            address: alloy_sol_types::private::Address,
            __provider: P,
        ) -> Self {
            Self {
                address,
                provider: __provider,
                _network: ::core::marker::PhantomData,
            }
        }
        /// Returns a reference to the address.
        #[inline]
        pub const fn address(&self) -> &alloy_sol_types::private::Address {
            &self.address
        }
        /// Sets the address.
        #[inline]
        pub fn set_address(&mut self, address: alloy_sol_types::private::Address) {
            self.address = address;
        }
        /// Sets the address and returns `self`.
        pub fn at(mut self, address: alloy_sol_types::private::Address) -> Self {
            self.set_address(address);
            self
        }
        /// Returns a reference to the provider.
        #[inline]
        pub const fn provider(&self) -> &P {
            &self.provider
        }
    }
    impl<P: ::core::clone::Clone, N> IP256AccountInstance<&P, N> {
        /// Clones the provider and returns a new instance with the cloned provider.
        #[inline]
        pub fn with_cloned_provider(self) -> IP256AccountInstance<P, N> {
            IP256AccountInstance {
                address: self.address,
                provider: ::core::clone::Clone::clone(&self.provider),
                _network: ::core::marker::PhantomData,
            }
        }
    }
    /// Function calls.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > IP256AccountInstance<P, N> {
        /// Creates a new call builder using this contract instance's provider and address.
        ///
        /// Note that the call can be any function call, not just those defined in this
        /// contract. Prefer using the other methods for building type-safe contract calls.
        pub fn call_builder<C: alloy_sol_types::SolCall>(
            &self,
            call: &C,
        ) -> alloy_contract::SolCallBuilder<&P, C, N> {
            alloy_contract::SolCallBuilder::new_sol(&self.provider, &self.address, call)
        }
    }
    /// Event filters.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > IP256AccountInstance<P, N> {
        /// Creates a new event filter using this contract instance's provider and address.
        ///
        /// Note that the type can be any event, not just those defined in this contract.
        /// Prefer using the other methods for building type-safe event filters.
        pub fn event_filter<E: alloy_sol_types::SolEvent>(
            &self,
        ) -> alloy_contract::Event<&P, E, N> {
            alloy_contract::Event::new_sol(&self.provider, &self.address)
        }
    }
}
/**

Generated by the following Solidity interface...
```solidity
library IP256Account {
    struct ExternalIdentity {
        PublicKey ownerKey;
        bytes32 nullifierKeyCommitment;
        GrumpkinPoint discoveryKey;
        GrumpkinPoint encryptionKey;
    }
    struct GrumpkinPoint {
        uint256 x;
        uint256 y;
    }
    struct PublicKey {
        bytes32 x;
        bytes32 y;
    }
}

interface P256AccountFactory {
    error FailedDeployment();
    error InsufficientBalance(uint256 balance, uint256 needed);

    constructor();

    function IMPLEMENTATION() external view returns (address);
    function createAccount(IP256Account.ExternalIdentity memory externalIdentity, bytes32 nextKeyDigest) external returns (address account);
    function getAddress(IP256Account.ExternalIdentity memory externalIdentity, bytes32 nextKeyDigest) external view returns (address account);
}
```

...which was generated by the following JSON ABI:
```json
[
  {
    "type": "constructor",
    "inputs": [],
    "stateMutability": "nonpayable"
  },
  {
    "type": "function",
    "name": "IMPLEMENTATION",
    "inputs": [],
    "outputs": [
      {
        "name": "",
        "type": "address",
        "internalType": "address"
      }
    ],
    "stateMutability": "view"
  },
  {
    "type": "function",
    "name": "createAccount",
    "inputs": [
      {
        "name": "externalIdentity",
        "type": "tuple",
        "internalType": "struct IP256Account.ExternalIdentity",
        "components": [
          {
            "name": "ownerKey",
            "type": "tuple",
            "internalType": "struct IP256Account.PublicKey",
            "components": [
              {
                "name": "x",
                "type": "bytes32",
                "internalType": "bytes32"
              },
              {
                "name": "y",
                "type": "bytes32",
                "internalType": "bytes32"
              }
            ]
          },
          {
            "name": "nullifierKeyCommitment",
            "type": "bytes32",
            "internalType": "bytes32"
          },
          {
            "name": "discoveryKey",
            "type": "tuple",
            "internalType": "struct IP256Account.GrumpkinPoint",
            "components": [
              {
                "name": "x",
                "type": "uint256",
                "internalType": "uint256"
              },
              {
                "name": "y",
                "type": "uint256",
                "internalType": "uint256"
              }
            ]
          },
          {
            "name": "encryptionKey",
            "type": "tuple",
            "internalType": "struct IP256Account.GrumpkinPoint",
            "components": [
              {
                "name": "x",
                "type": "uint256",
                "internalType": "uint256"
              },
              {
                "name": "y",
                "type": "uint256",
                "internalType": "uint256"
              }
            ]
          }
        ]
      },
      {
        "name": "nextKeyDigest",
        "type": "bytes32",
        "internalType": "bytes32"
      }
    ],
    "outputs": [
      {
        "name": "account",
        "type": "address",
        "internalType": "address"
      }
    ],
    "stateMutability": "nonpayable"
  },
  {
    "type": "function",
    "name": "getAddress",
    "inputs": [
      {
        "name": "externalIdentity",
        "type": "tuple",
        "internalType": "struct IP256Account.ExternalIdentity",
        "components": [
          {
            "name": "ownerKey",
            "type": "tuple",
            "internalType": "struct IP256Account.PublicKey",
            "components": [
              {
                "name": "x",
                "type": "bytes32",
                "internalType": "bytes32"
              },
              {
                "name": "y",
                "type": "bytes32",
                "internalType": "bytes32"
              }
            ]
          },
          {
            "name": "nullifierKeyCommitment",
            "type": "bytes32",
            "internalType": "bytes32"
          },
          {
            "name": "discoveryKey",
            "type": "tuple",
            "internalType": "struct IP256Account.GrumpkinPoint",
            "components": [
              {
                "name": "x",
                "type": "uint256",
                "internalType": "uint256"
              },
              {
                "name": "y",
                "type": "uint256",
                "internalType": "uint256"
              }
            ]
          },
          {
            "name": "encryptionKey",
            "type": "tuple",
            "internalType": "struct IP256Account.GrumpkinPoint",
            "components": [
              {
                "name": "x",
                "type": "uint256",
                "internalType": "uint256"
              },
              {
                "name": "y",
                "type": "uint256",
                "internalType": "uint256"
              }
            ]
          }
        ]
      },
      {
        "name": "nextKeyDigest",
        "type": "bytes32",
        "internalType": "bytes32"
      }
    ],
    "outputs": [
      {
        "name": "account",
        "type": "address",
        "internalType": "address"
      }
    ],
    "stateMutability": "view"
  },
  {
    "type": "error",
    "name": "FailedDeployment",
    "inputs": []
  },
  {
    "type": "error",
    "name": "InsufficientBalance",
    "inputs": [
      {
        "name": "balance",
        "type": "uint256",
        "internalType": "uint256"
      },
      {
        "name": "needed",
        "type": "uint256",
        "internalType": "uint256"
      }
    ]
  }
]
```*/
#[allow(
    non_camel_case_types,
    non_snake_case,
    clippy::pub_underscore_fields,
    clippy::style,
    clippy::empty_structs_with_brackets
)]
pub mod P256AccountFactory {
    use super::*;
    use alloy::sol_types as alloy_sol_types;
    /// The creation / init bytecode of the contract.
    ///
    /// ```text
    ///0x60a08060405234608057612d2f8181016001600160401b03811183821017606c578291610517833903905ff080156061576001600160a01b031660805260405161049290816100858239608051818181605c0152818161016c01526102a40152f35b6040513d5f823e3d90fd5b634e487b7160e01b5f52604160045260245ffd5b5f80fdfe60808060405260033611610011575f80fd5b5f3560e01c9081633a4741bd14610124575080635d9df0c41461010b5763b8b3617e1461003c575f80fd5b346101075760206100e961005861005236610190565b9061043a565b30907f000000000000000000000000000000000000000000000000000000000000000073ffffffffffffffffffffffffffffffffffffffff926055926043926040519260388401526f5af43d82803e903d91602b57fd5bf3ff60248401526014830152733d602d80600a3d3981f3363d3d373d3d3d363d73825260588201526037600c820120607882015201201690565b73ffffffffffffffffffffffffffffffffffffffff60405191168152f35b5f80fd5b346101075760206100e961011e36610190565b90610295565b34610107575f7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffc3601126101075760209073ffffffffffffffffffffffffffffffffffffffff7f0000000000000000000000000000000000000000000000000000000000000000168152f35b7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffc0161010081126101075760e0136101075760049060e43590565b90601f7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe0910116810190811067ffffffffffffffff82111761020c57604052565b7f4e487b71000000000000000000000000000000000000000000000000000000005f52604160045260245ffd5b60e0909392919361029161010082019580358352602081013560208401526040810135604084015261027b606084016060830160208091803584520135910152565b60a0808401910160208091803584520135910152565b0152565b9190916102a2838261043a565b7f000000000000000000000000000000000000000000000000000000000000000061033730838373ffffffffffffffffffffffffffffffffffffffff926055926043926040519260388401526f5af43d82803e903d91602b57fd5bf3ff60248401526014830152733d602d80600a3d3981f3363d3d373d3d3d363d73825260588201526037600c820120607882015201201690565b803b610433575080763d602d80600a3d3981f3363d3d373d3d3d363d7300000062ffffff6e5af43d82803e903d91602b57fd5bf39360881c16175f5260781b17602052603760095ff59073ffffffffffffffffffffffffffffffffffffffff821691821561040b5793823b15610107576103e3925f92836040518096819582947f357f535800000000000000000000000000000000000000000000000000000000845260048401610239565b03925af18015610400576103f45750565b5f6103fe916101cb565b565b6040513d5f823e3d90fd5b7fb06ebf3d000000000000000000000000000000000000000000000000000000005f5260045ffd5b9450505050565b9061047f61045391604051928391602083019586610239565b037fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe081018352826101cb565b5190209056fea164736f6c6343000826000a610160604052346101c3576040516100186040826101c7565b600b815260208101906a140c8d4d9058d8dbdd5b9d60aa1b8252604051916100416040846101c7565b600183526020830191603160f81b835261005a816101fe565b61012052610067846101fe565b61014052519020918260e05251902080610100524660a0526040519060208201927f8b73c3c69bb8fe3d512ecc4cf759cc79239f7b179b0ffacaa9a75d522b39400f8452604083015260608201524660808201523060a082015260a081526100d060c0826101c7565b5190206080523060c0525f516020612d0f5f395f51905f525460ff8160401c166101b4576002600160401b03196001600160401b0382160161015e575b604051612aa5908161026a823960805181611eb1015260a05181611f6e015260c05181611e82015260e05181611f0001526101005181611f260152610120518161181c015261014051816118460152f35b6001600160401b0319166001600160401b039081175f516020612d0f5f395f51905f52556040519081527fc7f505b2f371ae2175ee4913f4499e1f2633a7b5936321eed1cdaeb6115181d290602090a15f61010d565b63f92ee8a960e01b5f5260045ffd5b5f80fd5b601f909101601f19168101906001600160401b038211908210176101ea57604052565b634e487b7160e01b5f52604160045260245ffd5b601f81511161022957602081519101516020821061021a571790565b5f198260200360031b1b161790565b604460209160405192839163305a27a960e01b83528160048401528051918291826024860152018484015e5f828201840152601f01601f19168101030190fdfe6080806040526003361161001b575b503615610019575f80fd5b005b5f3560e01c90816301ffc9a7146114d257508063056386e214611375578063150b7a02146113075780631626ba7e14610f0e57806319822f7c14610e61578063357f535814610b335780633e1b081214610a9757806384b0196e146109c15780639e709602146105b4578063b0d691fe14610586578063bc197c81146104d6578063d03c7914146104ae578063d087d288146103f9578063e9ae5c53146101ac578063f23a6e611461013e5763ffa1ad74146100d7575f61000e565b3461013a575f60031936011261013a576101366040516100f8604082611637565b600581527f322e302e30000000000000000000000000000000000000000000000000000000602082015260405191829160208352602083019061172c565b0390f35b5f80fd5b3461013a5760a060031936011261013a57610157611570565b50610160611593565b5060843567ffffffffffffffff811161013a576101819036906004016116ac565b5060206040517ff23a6e61000000000000000000000000000000000000000000000000000000008152f35b6101b5366116f8565b9173433709009b8330fda32311df1c2afa402ed8d009331480156103f0575b156103c4576101e2906118ad565b1561039c5760208210610360578160201161013a578035601f19830181116103605761021c610216602083018386866119ce565b906119e6565b9267ffffffffffffffff8411908115610388575b50610360570160200161024282611751565b906102506040519283611637565b828252601f1961025f84611751565b015f5b81811061034f5750505f5b83811061027657005b610281818584611a5b565b359073ffffffffffffffffffffffffffffffffffffffff821680830361013a575f809160019460206102b4868b8a611a5b565b01356102ce6102c4878c8b611a5b565b60408101906117c6565b929093158514610349575030925b826040519384928337810185815203925af13d1561033d576103203d6103018161165a565b9061030f6040519283611637565b81529182903d5f602084013e6126be565b5061032b8286611ac8565b526103368185611ac8565b500161026d565b610320606080926126be565b926102dc565b806060602080938701015201610262565b7feb0bcc5d000000000000000000000000000000000000000000000000000000005f5260045ffd5b9050601f19828560051b9203011084610230565b7f7f181275000000000000000000000000000000000000000000000000000000005f5260045ffd5b7f7cf8632b000000000000000000000000000000000000000000000000000000005f523360045260245ffd5b503033146101d4565b3461013a575f60031936011261013a576040517f35567e1a0000000000000000000000000000000000000000000000000000000081523060048201525f602482015260208160448173433709009b8330fda32311df1c2afa402ed8d0095afa80156104a3575f90610470575b604051908152602090f35b506020813d60201161049b575b8161048a60209383611637565b8101031261013a5760209051610465565b3d915061047d565b6040513d5f823e3d90fd5b3461013a57602060031936011261013a5760206104cc6004356118ad565b6040519015158152f35b3461013a5760a060031936011261013a576104ef611570565b506104f8611593565b5060443567ffffffffffffffff811161013a57610519903690600401611769565b5060643567ffffffffffffffff811161013a5761053a903690600401611769565b5060843567ffffffffffffffff811161013a5761055b9036906004016116ac565b5060206040517fbc197c81000000000000000000000000000000000000000000000000000000008152f35b3461013a575f60031936011261013a57602060405173433709009b8330fda32311df1c2afa402ed8d0098152f35b3461013a576003193601610120811261013a5760e0811261013a5760e435906101043567ffffffffffffffff811161013a576105f49036906004016116ca565b60095491600435916024359360205f6040518281019087825288604082015260408152610622606082611637565b604051918291518091835e8101838152039060025afa156104a3575f519080820361099357505061065161195f565b600a5495600187018097116109665760405160208101907f9298e9cb8e55b0ffbac3a624a6f4369ed7b8f89da0f71243f9b334bccc0c737c8252856040820152866060820152606081526106a6608082611637565b5190209260443593606435936084359060405160208101907fbd5c522c2532586087942e046f8727b240232508018fde5a560469d71ffd78528252876040820152836060820152606081526106fc608082611637565b5190209360205f8d60a435968b60c43599604051868101907fbd5c522c2532586087942e046f8727b240232508018fde5a560469d71ffd785282528b60408201528c606082015260608152610752608082611637565b5190209060405192878401947f7b4cf22c641a3abadbdfd8d172fd5479d35a05185550ea783169b216d6fe0bae865260408501526060840152608083015260a082015260a081526107a460c082611637565b51902060405190848201927f3d6a395caaa74cdb71b5d38f7310ebcc0056f6e67dc01b0a07216e3cf797036a8452306040840152606083015260808201528960a082015260a081526107f760c082611637565b604051918291518091835e8101838152039060025afa156104a3576108208a8a84845f51611a02565b1561093e57610830913691611676565b946040519661083e886115b6565b604080519b61084c8d6115ff565b1261013a57602086816109399a8f7f68f81eadc7f9d3c101f9b4dd76c7a5c2c30b0c72b657d35fa9817b6ea424c7fc9f8f908f85926040519161088e8361161b565b82528382015281528181019288845260406108aa3660646119a6565b958184019687526108bc3660a46119a6565b9860608501998a5284825285820152015251805160025501516003555160045551805160055501516006555180516007550151600855856009558b600a55604051998a998a5260208a015260408901526060880152608087015260a086015260c085015260e084015261012061010084015261012083019061172c565b0390a2005b7f5555585a000000000000000000000000000000000000000000000000000000005f5260045ffd5b7f4e487b71000000000000000000000000000000000000000000000000000000005f52601160045260245ffd5b7f9aa751e0000000000000000000000000000000000000000000000000000000005f5260045260245260445ffd5b3461013a575f60031936011261013a577fff00000000000000000000000000000000000000000000000000000000000000610a4873ffffffffffffffffffffffffffffffffffffffff610a3a610a15611817565b97946040999397919699949294519a8b9a168a5260e060208b015260e08a019061172c565b9088820360408a015261172c565b93606087015216608085015260a084015282810360c0840152602080835192838152019201905f5b818110610a7e575050500390f35b8251845285945060209384019390920191600101610a70565b3461013a57602060031936011261013a5760043577ffffffffffffffffffffffffffffffffffffffffffffffff811680910361013a57604051907f35567e1a000000000000000000000000000000000000000000000000000000008252306004830152602482015260208160448173433709009b8330fda32311df1c2afa402ed8d0095afa80156104a3575f9061047057604051908152602090f35b3461013a576003193601610100811261013a5760e0811261013a5760e4357ff0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a00549060ff8260401c16159167ffffffffffffffff811680159081610e59575b6001149081610e4f575b159081610e46575b50610e1e578260017fffffffffffffffffffffffffffffffffffffffffffffffff00000000000000008316177ff0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a0055610dc9575b50610bff61195f565b604051602093610c0f8583611637565b5f8252604051610c1e816115b6565b6040805192610c2c846115ff565b1261013a57610d2e7f68f81eadc7f9d3c101f9b4dd76c7a5c2c30b0c72b657d35fa9817b6ea424c7fc935f9560405194610c658661161b565b89600435958688526024359788838201528352816044359381810185815282610c8f3660646119a6565b92604081019384528e6040610ca53660a46119a6565b97606084019889528381528b858201520152518051600255015160035551600455518051600555015160065551805160075501516008558160095587600a5560405195869586528a86015260408501526064356060850152608435608085015260a43560a085015260c43560c085015260e084015261012061010084015261012083019061172c565b0390a2610d3757005b7fc7f505b2f371ae2175ee4913f4499e1f2633a7b5936321eed1cdaeb6115181d2907fffffffffffffffffffffffffffffffffffffffffffffff00ffffffffffffffff7ff0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a0054167ff0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a005560405160018152a1005b7fffffffffffffffffffffffffffffffffffffffffffffff0000000000000000001668010000000000000001177ff0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a005583610bf6565b7ff92ee8a9000000000000000000000000000000000000000000000000000000005f5260045ffd5b90501585610ba3565b303b159150610b9b565b849150610b91565b3461013a57606060031936011261013a5760043567ffffffffffffffff811161013a57610120600319823603011261013a5760443573433709009b8330fda32311df1c2afa402ed8d00933036103c457610ed1610ec88361010460209501906004016117c6565b90602435611e1e565b15610f06575f905b80610ee8575b50604051908152f35b5f8080809381604051610efb8982611637565b52335af15082610edf565b600190610ed9565b3461013a57610f38610f1f366116f8565b81610f2c82809694611adc565b90979197949394611c55565b9298610f778186604291604051917f19010000000000000000000000000000000000000000000000000000000000008352600283015260228201522090565b8b14998a6112fd575b8a6110f4575b50505050505050508215611074575b505015610fec57505060207f1626ba7e000000000000000000000000000000000000000000000000000000005b7fffffffff0000000000000000000000000000000000000000000000000000000060405191168152f35b7f773977397739773977397739773977397739773977397739773977397739773914908161106b575b50156110435760207f7739000100000000000000000000000000000000000000000000000000000000610fc2565b60207fffffffff00000000000000000000000000000000000000000000000000000000610fc2565b90501581611015565b6110ed92506110e8611084611e6b565b7f983e65e5148e570cd828ead231ee759a8d7958721a768f93bc4483ba005c32de5f528560205260405f2090604291604051917f19010000000000000000000000000000000000000000000000000000000000008352600283015260228201522090565b611e1e565b8284610f95565b6111af989a509173ffffffffffffffffffffffffffffffffffffffff93916110e8969593611120611817565b509390919994506020819b939b519101209960208151910120986040519960208b019b8c5260408b015260608a015216608088015260a087015260a0865261116960c087611637565b846111bd57505050505050505f90604291604051917f19010000000000000000000000000000000000000000000000000000000000008352600283015260228201522090565b918580808080808080610f86565b61128e605c6112c196602e8460609860405196848895602087019a7f5479706564446174615369676e280000000000000000000000000000000000008c52868801378501917f20636f6e74656e74732c737472696e67206e616d652c737472696e6720766572858401527f73696f6e2c75696e7432353620636861696e49642c6164647265737320766572604e8401527f696679696e67436f6e74726163742c627974657333322073616c742900000000606e840152608a83013701015f838201520301601f198101835282611637565b519020946040519485926020840197885260408401525180918484015e81015f838201520301601f198101835282611637565b51902090604291604051917f19010000000000000000000000000000000000000000000000000000000000008352600283015260228201522090565b8315159a50610f80565b3461013a57608060031936011261013a57611320611570565b50611329611593565b5060643567ffffffffffffffff811161013a5761134a9036906004016116ac565b5060206040517f150b7a02000000000000000000000000000000000000000000000000000000008152f35b3461013a575f60031936011261013a575f60408051611393816115b6565b815161139e816115ff565b82516113a98161161b565b848152846020820152815283602082015282516113c58161161b565b8481528460208201528382015282516113dd8161161b565b848152846020820152606082015281528260208201520152610120604051611404816115b6565b60405190611411826115ff565b60405161141d8161161b565b6002548152600354602082015282526004546020830190815260206040516114448161161b565b6005548152600654828201526040850190815281604051916114658361161b565b60075483526008548284015260608701928352868652600954948287019586526040600a54970196875282604051985180518a5201518389015251604088015251805160608801520151608086015251805160a0860152015160c08401525160e083015251610100820152f35b3461013a57602060031936011261013a57600435907fffffffff00000000000000000000000000000000000000000000000000000000821680920361013a57817f4e2312e00000000000000000000000000000000000000000000000000000000060209314908115611546575b5015158152f35b7f01ffc9a7000000000000000000000000000000000000000000000000000000009150148361153f565b6004359073ffffffffffffffffffffffffffffffffffffffff8216820361013a57565b6024359073ffffffffffffffffffffffffffffffffffffffff8216820361013a57565b6060810190811067ffffffffffffffff8211176115d257604052565b7f4e487b71000000000000000000000000000000000000000000000000000000005f52604160045260245ffd5b6080810190811067ffffffffffffffff8211176115d257604052565b6040810190811067ffffffffffffffff8211176115d257604052565b90601f601f19910116810190811067ffffffffffffffff8211176115d257604052565b67ffffffffffffffff81116115d257601f01601f191660200190565b9291926116828261165a565b916116906040519384611637565b82948184528183011161013a578281602093845f960137010152565b9080601f8301121561013a578160206116c793359101611676565b90565b9181601f8401121561013a5782359167ffffffffffffffff831161013a576020838186019501011161013a57565b90604060031983011261013a57600435916024359067ffffffffffffffff821161013a57611728916004016116ca565b9091565b90601f19601f602080948051918291828752018686015e5f8582860101520116010190565b67ffffffffffffffff81116115d25760051b60200190565b9080601f8301121561013a57813561178081611751565b9261178e6040519485611637565b81845260208085019260051b82010192831161013a57602001905b8282106117b65750505090565b81358152602091820191016117a9565b9035907fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe18136030182121561013a570180359067ffffffffffffffff821161013a5760200191813603831361013a57565b6118407f0000000000000000000000000000000000000000000000000000000000000000612011565b9061186a7f0000000000000000000000000000000000000000000000000000000000000000612011565b90604051611879602082611637565b5f81525f3681377f0f00000000000000000000000000000000000000000000000000000000000000939291469130915f9190565b7fff000000000000000000000000000000000000000000000000000000000000008116907f01000000000000000000000000000000000000000000000000000000000000007fff000000000000000000000000000000000000000000000000000000000000008260081b1692149182611956575b508161192b575090565b7fffffffff00000000000000000000000000000000000000000000000000000000915060301b161590565b1591505f611921565b60243560043561196f8282611f94565b15611978575050565b7f3c5e3fbe000000000000000000000000000000000000000000000000000000005f5260045260245260445ffd5b919082604091031261013a576040516119be8161161b565b6020808294803584520135910152565b9093929384831161013a57841161013a578101920390565b3590602081106119f4575090565b5f199060200360031b1b1690565b9392919060408203611a52578160201161013a57611a2a906020601f198235940191016119e6565b90611a388484848489612151565b90959015611a4857505050505090565b6116c7955061226d565b50505050505f90565b9190811015611a9b5760051b810135907fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa18136030182121561013a570190565b7f4e487b71000000000000000000000000000000000000000000000000000000005f52603260045260245ffd5b8051821015611a9b5760209160051b010190565b909160428310611c39577ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe830191611b16848481846119ce565b90357fffff00000000000000000000000000000000000000000000000000000000000081169160028110611c04575b505060f01c806042018510611bf2578403917ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe83017fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffbe7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffde850194019486861161013a57611728918497611bec61021683611be46102168b8d878d6119ce565b99848a6119ce565b956119ce565b505f9350839250829182915081908190565b7fffff0000000000000000000000000000000000000000000000000000000000009250829060020360031b1b16165f80611b45565b5f92508291508190819081908190565b90821015611a9b570190565b81611c67575b50505f905f905f905f90565b5f198201828111610966577fff00000000000000000000000000000000000000000000000000000000000000611cbf7f2900000000000000000000000000000000000000000000000000000000000000928585611c49565b351603611d70575f915b808310611cdc575b5050505b5f80611c5b565b9091927fff00000000000000000000000000000000000000000000000000000000000000611d0b858486611c49565b35167f28000000000000000000000000000000000000000000000000000000000000008103611d4f57508315611d495781841161013a578293929190565b92611cd1565b611d5e90949194939293612068565b611d6b5760010191611cc9565b611cd1565b81805b611d80575b505050611cd5565b5f19810181811161096657611db77fff00000000000000000000000000000000000000000000000000000000000000918585611c49565b35167f29000000000000000000000000000000000000000000000000000000000000008103611dfd5750909192611df0848381866119ce565b94831161013a5793929190565b611e0690612068565b611e19578015610966575f190180611d73565b611d78565b5f602091939293604051838101918252838152611e3c604082611637565b604051918291518091835e8101838152039060025afa156104a3576116c7915f51916002549160035493611a02565b73ffffffffffffffffffffffffffffffffffffffff7f000000000000000000000000000000000000000000000000000000000000000016301480611f6b575b15611ed3577f000000000000000000000000000000000000000000000000000000000000000090565b60405160208101907f8b73c3c69bb8fe3d512ecc4cf759cc79239f7b179b0ffacaa9a75d522b39400f82527f000000000000000000000000000000000000000000000000000000000000000060408201527f000000000000000000000000000000000000000000000000000000000000000060608201524660808201523060a082015260a08152611f6560c082611637565b51902090565b507f00000000000000000000000000000000000000000000000000000000000000004614611eaa565b7fffffffff00000001000000000000000000000000ffffffffffffffffffffffff80807f5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b8185817fffffffff00000001000000000000000000000000fffffffffffffffffffffffc81838009080908818580091493109110161690565b60ff811690601f8211612040576040519161202d604084611637565b6020808452838101919036833783525290565b7fb3512b0c000000000000000000000000000000000000000000000000000000005f5260045ffd5b7fff00000000000000000000000000000000000000000000000000000000000000168015908115612127575b81156120fd575b81156120d3575b81156120ac575090565b7f290000000000000000000000000000000000000000000000000000000000000091501490565b7f2800000000000000000000000000000000000000000000000000000000000000811491506120a2565b7f2c000000000000000000000000000000000000000000000000000000000000008114915061209b565b7f200000000000000000000000000000000000000000000000000000000000000081149150612094565b9091929361215f8484612618565b15801561225c575b156121785750505050505f90600190565b6020945f9460a094604051948552878501526040840152606083015260808201528280526101005afa1561225a575f51156121b557600190600190565b60205f60a06040517fbb5a52f42f9c9261ed4361f59422a1e30036e7c32b270c8807a419feca6050238152600584820152600160408201527fa71af64de5126a4a4e02b7922d66ce9415ce88a4c9d25514d91082c8725ac95760608201527f5d47723c8fbe580bb369fec9c2665d8e30a435b9932645482e7c9f11e872296b60808201528280526101005afa1561225a575f5115612254575f90600190565b5f905f90565bfe5b506122678186611f94565b15612167565b9190939261227b8286612618565b158015612607575b611a5257604051936102006122988187611637565b5f5b8181106125f25750506020926124345f9360c0936040516122ba816115b6565b86815286888201528660408201528952604051916122d7836115b6565b82528682015260016040820152858801908152876124256040516122fa816115b6565b7f6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c29681527f4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f589820152600160408201526080830190815261241661240761236086516126fd565b926040860193845261237281516126fd565b906101008701918252612388885186519061273a565b966060810197885261239d895183519061273a565b60a08201526123af865183519061273a565b8c8201526123c0885183519061273a565b60e08201526123d2895184519061273a565b6101208201526123e5865184519061273a565b6101408201526101606123fb895185519061273a565b9101525190519061273a565b6101808d01818152955161273a565b6101a08c01525183519061273a565b6101c08a01525190519061273a565b6101e087015260405190848252848083015284604083015260608201527fffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc63254f60808201527fffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc63255160a082015260055afa5f5190156125e057807fffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551809286959495099309905f905f925f945f915b6080831061251c575050505091612516917fffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551936129de565b50061490565b866125be575b8160fe1c600c8260fc1c1617604061253a82876126ad565b510151612556575b5060019060021b9160021b920191906124de565b96919590948261259a5750505061256d85836126ad565b5151936001604061258d60206125838a886126ad565b51015198866126ad565b5101519695945b90612542565b906125b392916125ad60019899876126ad565b516127ec565b969195909594612594565b93956125cf91956125d59397612759565b91612759565b959194909493612522565b634e487b715f5260126020526024601cfd5b6020906125fd61268f565b818901520161229a565b506126128482611f94565b15612283565b908115159182612665575b508161265b575b81612633575090565b7f7fffffff800000007fffffffffffffffde737d56d38bcf4279dce5617e3192a89150111590565b801515915061262a565b7fffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc6325511191505f612623565b6040519061269c826115b6565b5f6040838281528260208201520152565b906010811015611a9b5760051b0190565b156126c65790565b8051156126d557602081519101fd5b7fd6bda275000000000000000000000000000000000000000000000000000000005f5260045ffd5b61271d9061270961268f565b508051906040602082015191015191612759565b906040519261272b846115b6565b83526020830152604082015290565b61271d9161274661268f565b50805160406020830151920151926127ec565b9290917fffffffff00000001000000000000000000000000ffffffffffffffffffffffff80918180868009968180808a818080808a800980097fffffffff00000001000000000000000000000000fffffffffffffffffffffffc09818088800960030908940960040991818080808087600209810381868009089c80096008098103938b82039008900908940960020990565b91939092935f945f945f946040810151907fffffffff00000001000000000000000000000000ffffffffffffffffffffffff8280097fffffffff00000001000000000000000000000000ffffffffffffffffffffffff858009927fffffffff00000001000000000000000000000000ffffffffffffffffffffffff80878609602085015109917fffffffff00000001000000000000000000000000ffffffffffffffffffffffff808681868103818d8189890990090896510991818381039189090890811585151694855f1461296d5750505050506001146128cf575b50505050565b7fffffffff00000001000000000000000000000000ffffffffffffffffffffffff8080809a508699508097985080969381808087819998099d838f94097fffffffff00000001000000000000000000000000fffffffffffffffffffffffc09818088800960030908940960040991818080808087600209810381868009089c80096008098103938b820390089009089409600209905f8080806128c9565b929b50935096507fffffffff00000001000000000000000000000000ffffffffffffffffffffffff80808080809c9d50809a995080985080969f508b8009809709958a098180876002098103818381038188800908089d098103938c8203900890090895099009905f8080806128c9565b92918015612a8e575f60c060209260405190848252848083015284604083015260608201527fffffffff00000001000000000000000000000000fffffffffffffffffffffffd60808201527fffffffff00000001000000000000000000000000ffffffffffffffffffffffff60a082015260055afa905f5191156125e0577fffffffff00000001000000000000000000000000ffffffffffffffffffffffff828180828196098097099509900990565b505090505f905f9056fea164736f6c6343000826000af0c57e16840df040f15088dc2f81fe391c3923bec73e23a9662efc9c229c6a00
    /// ```
    #[rustfmt::skip]
    #[allow(clippy::all)]
    pub static BYTECODE: alloy_sol_types::private::Bytes = alloy_sol_types::private::Bytes::from_static(
        b"`\xA0\x80`@R4`\x80Wa-/\x81\x81\x01`\x01`\x01`@\x1B\x03\x81\x11\x83\x82\x10\x17`lW\x82\x91a\x05\x17\x839\x03\x90_\xF0\x80\x15`aW`\x01`\x01`\xA0\x1B\x03\x16`\x80R`@Qa\x04\x92\x90\x81a\0\x85\x829`\x80Q\x81\x81\x81`\\\x01R\x81\x81a\x01l\x01Ra\x02\xA4\x01R\xF3[`@Q=_\x82>=\x90\xFD[cNH{q`\xE0\x1B_R`A`\x04R`$_\xFD[_\x80\xFD\xFE`\x80\x80`@R`\x036\x11a\0\x11W_\x80\xFD[_5`\xE0\x1C\x90\x81c:GA\xBD\x14a\x01$WP\x80c]\x9D\xF0\xC4\x14a\x01\x0BWc\xB8\xB3a~\x14a\0<W_\x80\xFD[4a\x01\x07W` a\0\xE9a\0Xa\0R6a\x01\x90V[\x90a\x04:V[0\x90\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x92`U\x92`C\x92`@Q\x92`8\x84\x01RoZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\xFF`$\x84\x01R`\x14\x83\x01Rs=`-\x80`\n=9\x81\xF36==7===6=s\x82R`X\x82\x01R`7`\x0C\x82\x01 `x\x82\x01R\x01 \x16\x90V[s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF`@Q\x91\x16\x81R\xF3[_\x80\xFD[4a\x01\x07W` a\0\xE9a\x01\x1E6a\x01\x90V[\x90a\x02\x95V[4a\x01\x07W_\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC6\x01\x12a\x01\x07W` \x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x16\x81R\xF3[\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC\x01a\x01\0\x81\x12a\x01\x07W`\xE0\x13a\x01\x07W`\x04\x90`\xE45\x90V[\x90`\x1F\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xE0\x91\x01\x16\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x02\x0CW`@RV[\x7FNH{q\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`A`\x04R`$_\xFD[`\xE0\x90\x93\x92\x91\x93a\x02\x91a\x01\0\x82\x01\x95\x805\x83R` \x81\x015` \x84\x01R`@\x81\x015`@\x84\x01Ra\x02{``\x84\x01``\x83\x01` \x80\x91\x805\x84R\x015\x91\x01RV[`\xA0\x80\x84\x01\x91\x01` \x80\x91\x805\x84R\x015\x91\x01RV[\x01RV[\x91\x90\x91a\x02\xA2\x83\x82a\x04:V[\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x0370\x83\x83s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x92`U\x92`C\x92`@Q\x92`8\x84\x01RoZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\xFF`$\x84\x01R`\x14\x83\x01Rs=`-\x80`\n=9\x81\xF36==7===6=s\x82R`X\x82\x01R`7`\x0C\x82\x01 `x\x82\x01R\x01 \x16\x90V[\x80;a\x043WP\x80v=`-\x80`\n=9\x81\xF36==7===6=s\0\0\0b\xFF\xFF\xFFnZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\x93`\x88\x1C\x16\x17_R`x\x1B\x17` R`7`\t_\xF5\x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x16\x91\x82\x15a\x04\x0BW\x93\x82;\x15a\x01\x07Wa\x03\xE3\x92_\x92\x83`@Q\x80\x96\x81\x95\x82\x94\x7F5\x7FSX\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x84R`\x04\x84\x01a\x029V[\x03\x92Z\xF1\x80\x15a\x04\0Wa\x03\xF4WPV[_a\x03\xFE\x91a\x01\xCBV[V[`@Q=_\x82>=\x90\xFD[\x7F\xB0n\xBF=\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x94PPPPV[\x90a\x04\x7Fa\x04S\x91`@Q\x92\x83\x91` \x83\x01\x95\x86a\x029V[\x03\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xE0\x81\x01\x83R\x82a\x01\xCBV[Q\x90 \x90V\xFE\xA1dsolcC\0\x08&\0\na\x01``@R4a\x01\xC3W`@Qa\0\x18`@\x82a\x01\xC7V[`\x0B\x81R` \x81\x01\x90j\x14\x0C\x8DM\x90X\xD8\xDB\xDD[\x9D`\xAA\x1B\x82R`@Q\x91a\0A`@\x84a\x01\xC7V[`\x01\x83R` \x83\x01\x91`1`\xF8\x1B\x83Ra\0Z\x81a\x01\xFEV[a\x01 Ra\0g\x84a\x01\xFEV[a\x01@RQ\x90 \x91\x82`\xE0RQ\x90 \x80a\x01\0RF`\xA0R`@Q\x90` \x82\x01\x92\x7F\x8Bs\xC3\xC6\x9B\xB8\xFE=Q.\xCCL\xF7Y\xCCy#\x9F{\x17\x9B\x0F\xFA\xCA\xA9\xA7]R+9@\x0F\x84R`@\x83\x01R``\x82\x01RF`\x80\x82\x01R0`\xA0\x82\x01R`\xA0\x81Ra\0\xD0`\xC0\x82a\x01\xC7V[Q\x90 `\x80R0`\xC0R_Q` a-\x0F_9_Q\x90_RT`\xFF\x81`@\x1C\x16a\x01\xB4W`\x02`\x01`@\x1B\x03\x19`\x01`\x01`@\x1B\x03\x82\x16\x01a\x01^W[`@Qa*\xA5\x90\x81a\x02j\x829`\x80Q\x81a\x1E\xB1\x01R`\xA0Q\x81a\x1Fn\x01R`\xC0Q\x81a\x1E\x82\x01R`\xE0Q\x81a\x1F\0\x01Ra\x01\0Q\x81a\x1F&\x01Ra\x01 Q\x81a\x18\x1C\x01Ra\x01@Q\x81a\x18F\x01R\xF3[`\x01`\x01`@\x1B\x03\x19\x16`\x01`\x01`@\x1B\x03\x90\x81\x17_Q` a-\x0F_9_Q\x90_RU`@Q\x90\x81R\x7F\xC7\xF5\x05\xB2\xF3q\xAE!u\xEEI\x13\xF4I\x9E\x1F&3\xA7\xB5\x93c!\xEE\xD1\xCD\xAE\xB6\x11Q\x81\xD2\x90` \x90\xA1_a\x01\rV[c\xF9.\xE8\xA9`\xE0\x1B_R`\x04_\xFD[_\x80\xFD[`\x1F\x90\x91\x01`\x1F\x19\x16\x81\x01\x90`\x01`\x01`@\x1B\x03\x82\x11\x90\x82\x10\x17a\x01\xEAW`@RV[cNH{q`\xE0\x1B_R`A`\x04R`$_\xFD[`\x1F\x81Q\x11a\x02)W` \x81Q\x91\x01Q` \x82\x10a\x02\x1AW\x17\x90V[_\x19\x82` \x03`\x03\x1B\x1B\x16\x17\x90V[`D` \x91`@Q\x92\x83\x91c0Z'\xA9`\xE0\x1B\x83R\x81`\x04\x84\x01R\x80Q\x91\x82\x91\x82`$\x86\x01R\x01\x84\x84\x01^_\x82\x82\x01\x84\x01R`\x1F\x01`\x1F\x19\x16\x81\x01\x03\x01\x90\xFD\xFE`\x80\x80`@R`\x036\x11a\0\x1BW[P6\x15a\0\x19W_\x80\xFD[\0[_5`\xE0\x1C\x90\x81c\x01\xFF\xC9\xA7\x14a\x14\xD2WP\x80c\x05c\x86\xE2\x14a\x13uW\x80c\x15\x0Bz\x02\x14a\x13\x07W\x80c\x16&\xBA~\x14a\x0F\x0EW\x80c\x19\x82/|\x14a\x0EaW\x80c5\x7FSX\x14a\x0B3W\x80c>\x1B\x08\x12\x14a\n\x97W\x80c\x84\xB0\x19n\x14a\t\xC1W\x80c\x9Ep\x96\x02\x14a\x05\xB4W\x80c\xB0\xD6\x91\xFE\x14a\x05\x86W\x80c\xBC\x19|\x81\x14a\x04\xD6W\x80c\xD0<y\x14\x14a\x04\xAEW\x80c\xD0\x87\xD2\x88\x14a\x03\xF9W\x80c\xE9\xAE\\S\x14a\x01\xACW\x80c\xF2:na\x14a\x01>Wc\xFF\xA1\xADt\x14a\0\xD7W_a\0\x0EV[4a\x01:W_`\x03\x196\x01\x12a\x01:Wa\x016`@Qa\0\xF8`@\x82a\x167V[`\x05\x81R\x7F2.0.0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0` \x82\x01R`@Q\x91\x82\x91` \x83R` \x83\x01\x90a\x17,V[\x03\x90\xF3[_\x80\xFD[4a\x01:W`\xA0`\x03\x196\x01\x12a\x01:Wa\x01Wa\x15pV[Pa\x01`a\x15\x93V[P`\x845g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x01\x81\x906\x90`\x04\x01a\x16\xACV[P` `@Q\x7F\xF2:na\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81R\xF3[a\x01\xB56a\x16\xF8V[\x91sC7\t\0\x9B\x830\xFD\xA3#\x11\xDF\x1C*\xFA@.\xD8\xD0\t3\x14\x80\x15a\x03\xF0W[\x15a\x03\xC4Wa\x01\xE2\x90a\x18\xADV[\x15a\x03\x9CW` \x82\x10a\x03`W\x81` \x11a\x01:W\x805`\x1F\x19\x83\x01\x81\x11a\x03`Wa\x02\x1Ca\x02\x16` \x83\x01\x83\x86\x86a\x19\xCEV[\x90a\x19\xE6V[\x92g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x84\x11\x90\x81\x15a\x03\x88W[Pa\x03`W\x01` \x01a\x02B\x82a\x17QV[\x90a\x02P`@Q\x92\x83a\x167V[\x82\x82R`\x1F\x19a\x02_\x84a\x17QV[\x01_[\x81\x81\x10a\x03OWPP_[\x83\x81\x10a\x02vW\0[a\x02\x81\x81\x85\x84a\x1A[V[5\x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x16\x80\x83\x03a\x01:W_\x80\x91`\x01\x94` a\x02\xB4\x86\x8B\x8Aa\x1A[V[\x015a\x02\xCEa\x02\xC4\x87\x8C\x8Ba\x1A[V[`@\x81\x01\x90a\x17\xC6V[\x92\x90\x93\x15\x85\x14a\x03IWP0\x92[\x82`@Q\x93\x84\x92\x837\x81\x01\x85\x81R\x03\x92Z\xF1=\x15a\x03=Wa\x03 =a\x03\x01\x81a\x16ZV[\x90a\x03\x0F`@Q\x92\x83a\x167V[\x81R\x91\x82\x90=_` \x84\x01>a&\xBEV[Pa\x03+\x82\x86a\x1A\xC8V[Ra\x036\x81\x85a\x1A\xC8V[P\x01a\x02mV[a\x03 ``\x80\x92a&\xBEV[\x92a\x02\xDCV[\x80``` \x80\x93\x87\x01\x01R\x01a\x02bV[\x7F\xEB\x0B\xCC]\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x90P`\x1F\x19\x82\x85`\x05\x1B\x92\x03\x01\x10\x84a\x020V[\x7F\x7F\x18\x12u\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x7F|\xF8c+\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R3`\x04R`$_\xFD[P03\x14a\x01\xD4V[4a\x01:W_`\x03\x196\x01\x12a\x01:W`@Q\x7F5V~\x1A\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81R0`\x04\x82\x01R_`$\x82\x01R` \x81`D\x81sC7\t\0\x9B\x830\xFD\xA3#\x11\xDF\x1C*\xFA@.\xD8\xD0\tZ\xFA\x80\x15a\x04\xA3W_\x90a\x04pW[`@Q\x90\x81R` \x90\xF3[P` \x81=` \x11a\x04\x9BW[\x81a\x04\x8A` \x93\x83a\x167V[\x81\x01\x03\x12a\x01:W` \x90Qa\x04eV[=\x91Pa\x04}V[`@Q=_\x82>=\x90\xFD[4a\x01:W` `\x03\x196\x01\x12a\x01:W` a\x04\xCC`\x045a\x18\xADV[`@Q\x90\x15\x15\x81R\xF3[4a\x01:W`\xA0`\x03\x196\x01\x12a\x01:Wa\x04\xEFa\x15pV[Pa\x04\xF8a\x15\x93V[P`D5g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x05\x19\x906\x90`\x04\x01a\x17iV[P`d5g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x05:\x906\x90`\x04\x01a\x17iV[P`\x845g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x05[\x906\x90`\x04\x01a\x16\xACV[P` `@Q\x7F\xBC\x19|\x81\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81R\xF3[4a\x01:W_`\x03\x196\x01\x12a\x01:W` `@QsC7\t\0\x9B\x830\xFD\xA3#\x11\xDF\x1C*\xFA@.\xD8\xD0\t\x81R\xF3[4a\x01:W`\x03\x196\x01a\x01 \x81\x12a\x01:W`\xE0\x81\x12a\x01:W`\xE45\x90a\x01\x045g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x05\xF4\x906\x90`\x04\x01a\x16\xCAV[`\tT\x91`\x045\x91`$5\x93` _`@Q\x82\x81\x01\x90\x87\x82R\x88`@\x82\x01R`@\x81Ra\x06\"``\x82a\x167V[`@Q\x91\x82\x91Q\x80\x91\x83^\x81\x01\x83\x81R\x03\x90`\x02Z\xFA\x15a\x04\xA3W_Q\x90\x80\x82\x03a\t\x93WPPa\x06Qa\x19_V[`\nT\x95`\x01\x87\x01\x80\x97\x11a\tfW`@Q` \x81\x01\x90\x7F\x92\x98\xE9\xCB\x8EU\xB0\xFF\xBA\xC3\xA6$\xA6\xF46\x9E\xD7\xB8\xF8\x9D\xA0\xF7\x12C\xF9\xB34\xBC\xCC\x0Cs|\x82R\x85`@\x82\x01R\x86``\x82\x01R``\x81Ra\x06\xA6`\x80\x82a\x167V[Q\x90 \x92`D5\x93`d5\x93`\x845\x90`@Q` \x81\x01\x90\x7F\xBD\\R,%2X`\x87\x94.\x04o\x87'\xB2@#%\x08\x01\x8F\xDEZV\x04i\xD7\x1F\xFDxR\x82R\x87`@\x82\x01R\x83``\x82\x01R``\x81Ra\x06\xFC`\x80\x82a\x167V[Q\x90 \x93` _\x8D`\xA45\x96\x8B`\xC45\x99`@Q\x86\x81\x01\x90\x7F\xBD\\R,%2X`\x87\x94.\x04o\x87'\xB2@#%\x08\x01\x8F\xDEZV\x04i\xD7\x1F\xFDxR\x82R\x8B`@\x82\x01R\x8C``\x82\x01R``\x81Ra\x07R`\x80\x82a\x167V[Q\x90 \x90`@Q\x92\x87\x84\x01\x94\x7F{L\xF2,d\x1A:\xBA\xDB\xDF\xD8\xD1r\xFDTy\xD3Z\x05\x18UP\xEAx1i\xB2\x16\xD6\xFE\x0B\xAE\x86R`@\x85\x01R``\x84\x01R`\x80\x83\x01R`\xA0\x82\x01R`\xA0\x81Ra\x07\xA4`\xC0\x82a\x167V[Q\x90 `@Q\x90\x84\x82\x01\x92\x7F=j9\\\xAA\xA7L\xDBq\xB5\xD3\x8Fs\x10\xEB\xCC\0V\xF6\xE6}\xC0\x1B\n\x07!n<\xF7\x97\x03j\x84R0`@\x84\x01R``\x83\x01R`\x80\x82\x01R\x89`\xA0\x82\x01R`\xA0\x81Ra\x07\xF7`\xC0\x82a\x167V[`@Q\x91\x82\x91Q\x80\x91\x83^\x81\x01\x83\x81R\x03\x90`\x02Z\xFA\x15a\x04\xA3Wa\x08 \x8A\x8A\x84\x84_Qa\x1A\x02V[\x15a\t>Wa\x080\x916\x91a\x16vV[\x94`@Q\x96a\x08>\x88a\x15\xB6V[`@\x80Q\x9Ba\x08L\x8Da\x15\xFFV[\x12a\x01:W` \x86\x81a\t9\x9A\x8F\x7Fh\xF8\x1E\xAD\xC7\xF9\xD3\xC1\x01\xF9\xB4\xDDv\xC7\xA5\xC2\xC3\x0B\x0Cr\xB6W\xD3_\xA9\x81{n\xA4$\xC7\xFC\x9F\x8F\x90\x8F\x85\x92`@Q\x91a\x08\x8E\x83a\x16\x1BV[\x82R\x83\x82\x01R\x81R\x81\x81\x01\x92\x88\x84R`@a\x08\xAA6`da\x19\xA6V[\x95\x81\x84\x01\x96\x87Ra\x08\xBC6`\xA4a\x19\xA6V[\x98``\x85\x01\x99\x8AR\x84\x82R\x85\x82\x01R\x01RQ\x80Q`\x02U\x01Q`\x03UQ`\x04UQ\x80Q`\x05U\x01Q`\x06UQ\x80Q`\x07U\x01Q`\x08U\x85`\tU\x8B`\nU`@Q\x99\x8A\x99\x8AR` \x8A\x01R`@\x89\x01R``\x88\x01R`\x80\x87\x01R`\xA0\x86\x01R`\xC0\x85\x01R`\xE0\x84\x01Ra\x01 a\x01\0\x84\x01Ra\x01 \x83\x01\x90a\x17,V[\x03\x90\xA2\0[\x7FUUXZ\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x7FNH{q\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x11`\x04R`$_\xFD[\x7F\x9A\xA7Q\xE0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04R`$R`D_\xFD[4a\x01:W_`\x03\x196\x01\x12a\x01:W\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\nHs\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFFa\n:a\n\x15a\x18\x17V[\x97\x94`@\x99\x93\x97\x91\x96\x99\x94\x92\x94Q\x9A\x8B\x9A\x16\x8AR`\xE0` \x8B\x01R`\xE0\x8A\x01\x90a\x17,V[\x90\x88\x82\x03`@\x8A\x01Ra\x17,V[\x93``\x87\x01R\x16`\x80\x85\x01R`\xA0\x84\x01R\x82\x81\x03`\xC0\x84\x01R` \x80\x83Q\x92\x83\x81R\x01\x92\x01\x90_[\x81\x81\x10a\n~WPPP\x03\x90\xF3[\x82Q\x84R\x85\x94P` \x93\x84\x01\x93\x90\x92\x01\x91`\x01\x01a\npV[4a\x01:W` `\x03\x196\x01\x12a\x01:W`\x045w\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x16\x80\x91\x03a\x01:W`@Q\x90\x7F5V~\x1A\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x82R0`\x04\x83\x01R`$\x82\x01R` \x81`D\x81sC7\t\0\x9B\x830\xFD\xA3#\x11\xDF\x1C*\xFA@.\xD8\xD0\tZ\xFA\x80\x15a\x04\xA3W_\x90a\x04pW`@Q\x90\x81R` \x90\xF3[4a\x01:W`\x03\x196\x01a\x01\0\x81\x12a\x01:W`\xE0\x81\x12a\x01:W`\xE45\x7F\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0T\x90`\xFF\x82`@\x1C\x16\x15\x91g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x16\x80\x15\x90\x81a\x0EYW[`\x01\x14\x90\x81a\x0EOW[\x15\x90\x81a\x0EFW[Pa\x0E\x1EW\x82`\x01\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\x83\x16\x17\x7F\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0Ua\r\xC9W[Pa\x0B\xFFa\x19_V[`@Q` \x93a\x0C\x0F\x85\x83a\x167V[_\x82R`@Qa\x0C\x1E\x81a\x15\xB6V[`@\x80Q\x92a\x0C,\x84a\x15\xFFV[\x12a\x01:Wa\r.\x7Fh\xF8\x1E\xAD\xC7\xF9\xD3\xC1\x01\xF9\xB4\xDDv\xC7\xA5\xC2\xC3\x0B\x0Cr\xB6W\xD3_\xA9\x81{n\xA4$\xC7\xFC\x93_\x95`@Q\x94a\x0Ce\x86a\x16\x1BV[\x89`\x045\x95\x86\x88R`$5\x97\x88\x83\x82\x01R\x83R\x81`D5\x93\x81\x81\x01\x85\x81R\x82a\x0C\x8F6`da\x19\xA6V[\x92`@\x81\x01\x93\x84R\x8E`@a\x0C\xA56`\xA4a\x19\xA6V[\x97``\x84\x01\x98\x89R\x83\x81R\x8B\x85\x82\x01R\x01RQ\x80Q`\x02U\x01Q`\x03UQ`\x04UQ\x80Q`\x05U\x01Q`\x06UQ\x80Q`\x07U\x01Q`\x08U\x81`\tU\x87`\nU`@Q\x95\x86\x95\x86R\x8A\x86\x01R`@\x85\x01R`d5``\x85\x01R`\x845`\x80\x85\x01R`\xA45`\xA0\x85\x01R`\xC45`\xC0\x85\x01R`\xE0\x84\x01Ra\x01 a\x01\0\x84\x01Ra\x01 \x83\x01\x90a\x17,V[\x03\x90\xA2a\r7W\0[\x7F\xC7\xF5\x05\xB2\xF3q\xAE!u\xEEI\x13\xF4I\x9E\x1F&3\xA7\xB5\x93c!\xEE\xD1\xCD\xAE\xB6\x11Q\x81\xD2\x90\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x7F\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0T\x16\x7F\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0U`@Q`\x01\x81R\xA1\0[\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\0\x16h\x01\0\0\0\0\0\0\0\x01\x17\x7F\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0U\x83a\x0B\xF6V[\x7F\xF9.\xE8\xA9\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x90P\x15\x85a\x0B\xA3V[0;\x15\x91Pa\x0B\x9BV[\x84\x91Pa\x0B\x91V[4a\x01:W```\x03\x196\x01\x12a\x01:W`\x045g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x01 `\x03\x19\x826\x03\x01\x12a\x01:W`D5sC7\t\0\x9B\x830\xFD\xA3#\x11\xDF\x1C*\xFA@.\xD8\xD0\t3\x03a\x03\xC4Wa\x0E\xD1a\x0E\xC8\x83a\x01\x04` \x95\x01\x90`\x04\x01a\x17\xC6V[\x90`$5a\x1E\x1EV[\x15a\x0F\x06W_\x90[\x80a\x0E\xE8W[P`@Q\x90\x81R\xF3[_\x80\x80\x80\x93\x81`@Qa\x0E\xFB\x89\x82a\x167V[R3Z\xF1P\x82a\x0E\xDFV[`\x01\x90a\x0E\xD9V[4a\x01:Wa\x0F8a\x0F\x1F6a\x16\xF8V[\x81a\x0F,\x82\x80\x96\x94a\x1A\xDCV[\x90\x97\x91\x97\x94\x93\x94a\x1CUV[\x92\x98a\x0Fw\x81\x86`B\x91`@Q\x91\x7F\x19\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83R`\x02\x83\x01R`\"\x82\x01R \x90V[\x8B\x14\x99\x8Aa\x12\xFDW[\x8Aa\x10\xF4W[PPPPPPPP\x82\x15a\x10tW[PP\x15a\x0F\xECWPP` \x7F\x16&\xBA~\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0[\x7F\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0`@Q\x91\x16\x81R\xF3[\x7Fw9w9w9w9w9w9w9w9w9w9w9w9w9w9w9w9\x14\x90\x81a\x10kW[P\x15a\x10CW` \x7Fw9\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x0F\xC2V[` \x7F\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x0F\xC2V[\x90P\x15\x81a\x10\x15V[a\x10\xED\x92Pa\x10\xE8a\x10\x84a\x1EkV[\x7F\x98>e\xE5\x14\x8EW\x0C\xD8(\xEA\xD21\xEEu\x9A\x8DyXr\x1Av\x8F\x93\xBCD\x83\xBA\0\\2\xDE_R\x85` R`@_ \x90`B\x91`@Q\x91\x7F\x19\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83R`\x02\x83\x01R`\"\x82\x01R \x90V[a\x1E\x1EV[\x82\x84a\x0F\x95V[a\x11\xAF\x98\x9AP\x91s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x93\x91a\x10\xE8\x96\x95\x93a\x11 a\x18\x17V[P\x93\x90\x91\x99\x94P` \x81\x9B\x93\x9BQ\x91\x01 \x99` \x81Q\x91\x01 \x98`@Q\x99` \x8B\x01\x9B\x8CR`@\x8B\x01R``\x8A\x01R\x16`\x80\x88\x01R`\xA0\x87\x01R`\xA0\x86Ra\x11i`\xC0\x87a\x167V[\x84a\x11\xBDWPPPPPPP_\x90`B\x91`@Q\x91\x7F\x19\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83R`\x02\x83\x01R`\"\x82\x01R \x90V[\x91\x85\x80\x80\x80\x80\x80\x80\x80a\x0F\x86V[a\x12\x8E`\\a\x12\xC1\x96`.\x84``\x98`@Q\x96\x84\x88\x95` \x87\x01\x9A\x7FTypedDataSign(\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x8CR\x86\x88\x017\x85\x01\x91\x7F contents,string name,string ver\x85\x84\x01R\x7Fsion,uint256 chainId,address ver`N\x84\x01R\x7FifyingContract,bytes32 salt)\0\0\0\0`n\x84\x01R`\x8A\x83\x017\x01\x01_\x83\x82\x01R\x03\x01`\x1F\x19\x81\x01\x83R\x82a\x167V[Q\x90 \x94`@Q\x94\x85\x92` \x84\x01\x97\x88R`@\x84\x01RQ\x80\x91\x84\x84\x01^\x81\x01_\x83\x82\x01R\x03\x01`\x1F\x19\x81\x01\x83R\x82a\x167V[Q\x90 \x90`B\x91`@Q\x91\x7F\x19\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x83R`\x02\x83\x01R`\"\x82\x01R \x90V[\x83\x15\x15\x9APa\x0F\x80V[4a\x01:W`\x80`\x03\x196\x01\x12a\x01:Wa\x13 a\x15pV[Pa\x13)a\x15\x93V[P`d5g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x01:Wa\x13J\x906\x90`\x04\x01a\x16\xACV[P` `@Q\x7F\x15\x0Bz\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81R\xF3[4a\x01:W_`\x03\x196\x01\x12a\x01:W_`@\x80Qa\x13\x93\x81a\x15\xB6V[\x81Qa\x13\x9E\x81a\x15\xFFV[\x82Qa\x13\xA9\x81a\x16\x1BV[\x84\x81R\x84` \x82\x01R\x81R\x83` \x82\x01R\x82Qa\x13\xC5\x81a\x16\x1BV[\x84\x81R\x84` \x82\x01R\x83\x82\x01R\x82Qa\x13\xDD\x81a\x16\x1BV[\x84\x81R\x84` \x82\x01R``\x82\x01R\x81R\x82` \x82\x01R\x01Ra\x01 `@Qa\x14\x04\x81a\x15\xB6V[`@Q\x90a\x14\x11\x82a\x15\xFFV[`@Qa\x14\x1D\x81a\x16\x1BV[`\x02T\x81R`\x03T` \x82\x01R\x82R`\x04T` \x83\x01\x90\x81R` `@Qa\x14D\x81a\x16\x1BV[`\x05T\x81R`\x06T\x82\x82\x01R`@\x85\x01\x90\x81R\x81`@Q\x91a\x14e\x83a\x16\x1BV[`\x07T\x83R`\x08T\x82\x84\x01R``\x87\x01\x92\x83R\x86\x86R`\tT\x94\x82\x87\x01\x95\x86R`@`\nT\x97\x01\x96\x87R\x82`@Q\x98Q\x80Q\x8AR\x01Q\x83\x89\x01RQ`@\x88\x01RQ\x80Q``\x88\x01R\x01Q`\x80\x86\x01RQ\x80Q`\xA0\x86\x01R\x01Q`\xC0\x84\x01RQ`\xE0\x83\x01RQa\x01\0\x82\x01R\xF3[4a\x01:W` `\x03\x196\x01\x12a\x01:W`\x045\x90\x7F\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x82\x16\x80\x92\x03a\x01:W\x81\x7FN#\x12\xE0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0` \x93\x14\x90\x81\x15a\x15FW[P\x15\x15\x81R\xF3[\x7F\x01\xFF\xC9\xA7\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x91P\x14\x83a\x15?V[`\x045\x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x16\x82\x03a\x01:WV[`$5\x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x16\x82\x03a\x01:WV[``\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x15\xD2W`@RV[\x7FNH{q\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`A`\x04R`$_\xFD[`\x80\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x15\xD2W`@RV[`@\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x15\xD2W`@RV[\x90`\x1F`\x1F\x19\x91\x01\x16\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x15\xD2W`@RV[g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x15\xD2W`\x1F\x01`\x1F\x19\x16` \x01\x90V[\x92\x91\x92a\x16\x82\x82a\x16ZV[\x91a\x16\x90`@Q\x93\x84a\x167V[\x82\x94\x81\x84R\x81\x83\x01\x11a\x01:W\x82\x81` \x93\x84_\x96\x017\x01\x01RV[\x90\x80`\x1F\x83\x01\x12\x15a\x01:W\x81` a\x16\xC7\x935\x91\x01a\x16vV[\x90V[\x91\x81`\x1F\x84\x01\x12\x15a\x01:W\x825\x91g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x83\x11a\x01:W` \x83\x81\x86\x01\x95\x01\x01\x11a\x01:WV[\x90`@`\x03\x19\x83\x01\x12a\x01:W`\x045\x91`$5\x90g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11a\x01:Wa\x17(\x91`\x04\x01a\x16\xCAV[\x90\x91V[\x90`\x1F\x19`\x1F` \x80\x94\x80Q\x91\x82\x91\x82\x87R\x01\x86\x86\x01^_\x85\x82\x86\x01\x01R\x01\x16\x01\x01\x90V[g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x81\x11a\x15\xD2W`\x05\x1B` \x01\x90V[\x90\x80`\x1F\x83\x01\x12\x15a\x01:W\x815a\x17\x80\x81a\x17QV[\x92a\x17\x8E`@Q\x94\x85a\x167V[\x81\x84R` \x80\x85\x01\x92`\x05\x1B\x82\x01\x01\x92\x83\x11a\x01:W` \x01\x90[\x82\x82\x10a\x17\xB6WPPP\x90V[\x815\x81R` \x91\x82\x01\x91\x01a\x17\xA9V[\x905\x90\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xE1\x816\x03\x01\x82\x12\x15a\x01:W\x01\x805\x90g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11a\x01:W` \x01\x91\x816\x03\x83\x13a\x01:WV[a\x18@\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a \x11V[\x90a\x18j\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a \x11V[\x90`@Qa\x18y` \x82a\x167V[_\x81R_6\x817\x7F\x0F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x93\x92\x91F\x910\x91_\x91\x90V[\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x16\x90\x7F\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x82`\x08\x1B\x16\x92\x14\x91\x82a\x19VW[P\x81a\x19+WP\x90V[\x7F\xFF\xFF\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x91P`0\x1B\x16\x15\x90V[\x15\x91P_a\x19!V[`$5`\x045a\x19o\x82\x82a\x1F\x94V[\x15a\x19xWPPV[\x7F<^?\xBE\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04R`$R`D_\xFD[\x91\x90\x82`@\x91\x03\x12a\x01:W`@Qa\x19\xBE\x81a\x16\x1BV[` \x80\x82\x94\x805\x84R\x015\x91\x01RV[\x90\x93\x92\x93\x84\x83\x11a\x01:W\x84\x11a\x01:W\x81\x01\x92\x03\x90V[5\x90` \x81\x10a\x19\xF4WP\x90V[_\x19\x90` \x03`\x03\x1B\x1B\x16\x90V[\x93\x92\x91\x90`@\x82\x03a\x1ARW\x81` \x11a\x01:Wa\x1A*\x90` `\x1F\x19\x825\x94\x01\x91\x01a\x19\xE6V[\x90a\x1A8\x84\x84\x84\x84\x89a!QV[\x90\x95\x90\x15a\x1AHWPPPPP\x90V[a\x16\xC7\x95Pa\"mV[PPPPP_\x90V[\x91\x90\x81\x10\x15a\x1A\x9BW`\x05\x1B\x81\x015\x90\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xA1\x816\x03\x01\x82\x12\x15a\x01:W\x01\x90V[\x7FNH{q\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`2`\x04R`$_\xFD[\x80Q\x82\x10\x15a\x1A\x9BW` \x91`\x05\x1B\x01\x01\x90V[\x90\x91`B\x83\x10a\x1C9W\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFE\x83\x01\x91a\x1B\x16\x84\x84\x81\x84a\x19\xCEV[\x905\x7F\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x16\x91`\x02\x81\x10a\x1C\x04W[PP`\xF0\x1C\x80`B\x01\x85\x10a\x1B\xF2W\x84\x03\x91\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFE\x83\x01\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBE\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xDE\x85\x01\x94\x01\x94\x86\x86\x11a\x01:Wa\x17(\x91\x84\x97a\x1B\xECa\x02\x16\x83a\x1B\xE4a\x02\x16\x8B\x8D\x87\x8Da\x19\xCEV[\x99\x84\x8Aa\x19\xCEV[\x95a\x19\xCEV[P_\x93P\x83\x92P\x82\x91\x82\x91P\x81\x90\x81\x90V[\x7F\xFF\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x92P\x82\x90`\x02\x03`\x03\x1B\x1B\x16\x16_\x80a\x1BEV[_\x92P\x82\x91P\x81\x90\x81\x90\x81\x90\x81\x90V[\x90\x82\x10\x15a\x1A\x9BW\x01\x90V[\x81a\x1CgW[PP_\x90_\x90_\x90_\x90V[_\x19\x82\x01\x82\x81\x11a\tfW\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x1C\xBF\x7F)\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x92\x85\x85a\x1CIV[5\x16\x03a\x1DpW_\x91[\x80\x83\x10a\x1C\xDCW[PPP[_\x80a\x1C[V[\x90\x91\x92\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x1D\x0B\x85\x84\x86a\x1CIV[5\x16\x7F(\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x03a\x1DOWP\x83\x15a\x1DIW\x81\x84\x11a\x01:W\x82\x93\x92\x91\x90V[\x92a\x1C\xD1V[a\x1D^\x90\x94\x91\x94\x93\x92\x93a hV[a\x1DkW`\x01\x01\x91a\x1C\xC9V[a\x1C\xD1V[\x81\x80[a\x1D\x80W[PPPa\x1C\xD5V[_\x19\x81\x01\x81\x81\x11a\tfWa\x1D\xB7\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x91\x85\x85a\x1CIV[5\x16\x7F)\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x03a\x1D\xFDWP\x90\x91\x92a\x1D\xF0\x84\x83\x81\x86a\x19\xCEV[\x94\x83\x11a\x01:W\x93\x92\x91\x90V[a\x1E\x06\x90a hV[a\x1E\x19W\x80\x15a\tfW_\x19\x01\x80a\x1DsV[a\x1DxV[_` \x91\x93\x92\x93`@Q\x83\x81\x01\x91\x82R\x83\x81Ra\x1E<`@\x82a\x167V[`@Q\x91\x82\x91Q\x80\x91\x83^\x81\x01\x83\x81R\x03\x90`\x02Z\xFA\x15a\x04\xA3Wa\x16\xC7\x91_Q\x91`\x02T\x91`\x03T\x93a\x1A\x02V[s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x160\x14\x80a\x1FkW[\x15a\x1E\xD3W\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x90V[`@Q` \x81\x01\x90\x7F\x8Bs\xC3\xC6\x9B\xB8\xFE=Q.\xCCL\xF7Y\xCCy#\x9F{\x17\x9B\x0F\xFA\xCA\xA9\xA7]R+9@\x0F\x82R\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0`@\x82\x01R\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0``\x82\x01RF`\x80\x82\x01R0`\xA0\x82\x01R`\xA0\x81Ra\x1Fe`\xC0\x82a\x167V[Q\x90 \x90V[P\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0F\x14a\x1E\xAAV[\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x80\x7FZ\xC65\xD8\xAA:\x93\xE7\xB3\xEB\xBDUv\x98\x86\xBCe\x1D\x06\xB0\xCCS\xB0\xF6;\xCE<>'\xD2`K\x81\x85\x81\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC\x81\x83\x80\t\x08\t\x08\x81\x85\x80\t\x14\x93\x10\x91\x10\x16\x16\x90V[`\xFF\x81\x16\x90`\x1F\x82\x11a @W`@Q\x91a -`@\x84a\x167V[` \x80\x84R\x83\x81\x01\x91\x906\x837\x83RR\x90V[\x7F\xB3Q+\x0C\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x7F\xFF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x16\x80\x15\x90\x81\x15a!'W[\x81\x15a \xFDW[\x81\x15a \xD3W[\x81\x15a \xACWP\x90V[\x7F)\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x91P\x14\x90V[\x7F(\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x14\x91Pa \xA2V[\x7F,\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x14\x91Pa \x9BV[\x7F \0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x81\x14\x91Pa \x94V[\x90\x91\x92\x93a!_\x84\x84a&\x18V[\x15\x80\x15a\"\\W[\x15a!xWPPPPP_\x90`\x01\x90V[` \x94_\x94`\xA0\x94`@Q\x94\x85R\x87\x85\x01R`@\x84\x01R``\x83\x01R`\x80\x82\x01R\x82\x80Ra\x01\0Z\xFA\x15a\"ZW_Q\x15a!\xB5W`\x01\x90`\x01\x90V[` _`\xA0`@Q\x7F\xBBZR\xF4/\x9C\x92a\xEDCa\xF5\x94\"\xA1\xE3\x006\xE7\xC3+'\x0C\x88\x07\xA4\x19\xFE\xCA`P#\x81R`\x05\x84\x82\x01R`\x01`@\x82\x01R\x7F\xA7\x1A\xF6M\xE5\x12jJN\x02\xB7\x92-f\xCE\x94\x15\xCE\x88\xA4\xC9\xD2U\x14\xD9\x10\x82\xC8rZ\xC9W``\x82\x01R\x7F]Gr<\x8F\xBEX\x0B\xB3i\xFE\xC9\xC2f]\x8E0\xA45\xB9\x93&EH.|\x9F\x11\xE8r)k`\x80\x82\x01R\x82\x80Ra\x01\0Z\xFA\x15a\"ZW_Q\x15a\"TW_\x90`\x01\x90V[_\x90_\x90V[\xFE[Pa\"g\x81\x86a\x1F\x94V[\x15a!gV[\x91\x90\x93\x92a\"{\x82\x86a&\x18V[\x15\x80\x15a&\x07W[a\x1ARW`@Q\x93a\x02\0a\"\x98\x81\x87a\x167V[_[\x81\x81\x10a%\xF2WPP` \x92a$4_\x93`\xC0\x93`@Qa\"\xBA\x81a\x15\xB6V[\x86\x81R\x86\x88\x82\x01R\x86`@\x82\x01R\x89R`@Q\x91a\"\xD7\x83a\x15\xB6V[\x82R\x86\x82\x01R`\x01`@\x82\x01R\x85\x88\x01\x90\x81R\x87a$%`@Qa\"\xFA\x81a\x15\xB6V[\x7Fk\x17\xD1\xF2\xE1,BG\xF8\xBC\xE6\xE5c\xA4@\xF2w\x03}\x81-\xEB3\xA0\xF4\xA19E\xD8\x98\xC2\x96\x81R\x7FO\xE3B\xE2\xFE\x1A\x7F\x9B\x8E\xE7\xEBJ|\x0F\x9E\x16+\xCE3Wk1^\xCE\xCB\xB6@h7\xBFQ\xF5\x89\x82\x01R`\x01`@\x82\x01R`\x80\x83\x01\x90\x81Ra$\x16a$\x07a#`\x86Qa&\xFDV[\x92`@\x86\x01\x93\x84Ra#r\x81Qa&\xFDV[\x90a\x01\0\x87\x01\x91\x82Ra#\x88\x88Q\x86Q\x90a':V[\x96``\x81\x01\x97\x88Ra#\x9D\x89Q\x83Q\x90a':V[`\xA0\x82\x01Ra#\xAF\x86Q\x83Q\x90a':V[\x8C\x82\x01Ra#\xC0\x88Q\x83Q\x90a':V[`\xE0\x82\x01Ra#\xD2\x89Q\x84Q\x90a':V[a\x01 \x82\x01Ra#\xE5\x86Q\x84Q\x90a':V[a\x01@\x82\x01Ra\x01`a#\xFB\x89Q\x85Q\x90a':V[\x91\x01RQ\x90Q\x90a':V[a\x01\x80\x8D\x01\x81\x81R\x95Qa':V[a\x01\xA0\x8C\x01RQ\x83Q\x90a':V[a\x01\xC0\x8A\x01RQ\x90Q\x90a':V[a\x01\xE0\x87\x01R`@Q\x90\x84\x82R\x84\x80\x83\x01R\x84`@\x83\x01R``\x82\x01R\x7F\xFF\xFF\xFF\xFF\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBC\xE6\xFA\xAD\xA7\x17\x9E\x84\xF3\xB9\xCA\xC2\xFCc%O`\x80\x82\x01R\x7F\xFF\xFF\xFF\xFF\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBC\xE6\xFA\xAD\xA7\x17\x9E\x84\xF3\xB9\xCA\xC2\xFCc%Q`\xA0\x82\x01R`\x05Z\xFA_Q\x90\x15a%\xE0W\x80\x7F\xFF\xFF\xFF\xFF\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBC\xE6\xFA\xAD\xA7\x17\x9E\x84\xF3\xB9\xCA\xC2\xFCc%Q\x80\x92\x86\x95\x94\x95\t\x93\t\x90_\x90_\x92_\x94_\x91[`\x80\x83\x10a%\x1CWPPPP\x91a%\x16\x91\x7F\xFF\xFF\xFF\xFF\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBC\xE6\xFA\xAD\xA7\x17\x9E\x84\xF3\xB9\xCA\xC2\xFCc%Q\x93a)\xDEV[P\x06\x14\x90V[\x86a%\xBEW[\x81`\xFE\x1C`\x0C\x82`\xFC\x1C\x16\x17`@a%:\x82\x87a&\xADV[Q\x01Qa%VW[P`\x01\x90`\x02\x1B\x91`\x02\x1B\x92\x01\x91\x90a$\xDEV[\x96\x91\x95\x90\x94\x82a%\x9AWPPPa%m\x85\x83a&\xADV[QQ\x93`\x01`@a%\x8D` a%\x83\x8A\x88a&\xADV[Q\x01Q\x98\x86a&\xADV[Q\x01Q\x96\x95\x94[\x90a%BV[\x90a%\xB3\x92\x91a%\xAD`\x01\x98\x99\x87a&\xADV[Qa'\xECV[\x96\x91\x95\x90\x95\x94a%\x94V[\x93\x95a%\xCF\x91\x95a%\xD5\x93\x97a'YV[\x91a'YV[\x95\x91\x94\x90\x94\x93a%\"V[cNH{q_R`\x12` R`$`\x1C\xFD[` \x90a%\xFDa&\x8FV[\x81\x89\x01R\x01a\"\x9AV[Pa&\x12\x84\x82a\x1F\x94V[\x15a\"\x83V[\x90\x81\x15\x15\x91\x82a&eW[P\x81a&[W[\x81a&3WP\x90V[\x7F\x7F\xFF\xFF\xFF\x80\0\0\0\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xDEs}V\xD3\x8B\xCFBy\xDC\xE5a~1\x92\xA8\x91P\x11\x15\x90V[\x80\x15\x15\x91Pa&*V[\x7F\xFF\xFF\xFF\xFF\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xBC\xE6\xFA\xAD\xA7\x17\x9E\x84\xF3\xB9\xCA\xC2\xFCc%Q\x11\x91P_a&#V[`@Q\x90a&\x9C\x82a\x15\xB6V[_`@\x83\x82\x81R\x82` \x82\x01R\x01RV[\x90`\x10\x81\x10\x15a\x1A\x9BW`\x05\x1B\x01\x90V[\x15a&\xC6W\x90V[\x80Q\x15a&\xD5W` \x81Q\x91\x01\xFD[\x7F\xD6\xBD\xA2u\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[a'\x1D\x90a'\ta&\x8FV[P\x80Q\x90`@` \x82\x01Q\x91\x01Q\x91a'YV[\x90`@Q\x92a'+\x84a\x15\xB6V[\x83R` \x83\x01R`@\x82\x01R\x90V[a'\x1D\x91a'Fa&\x8FV[P\x80Q`@` \x83\x01Q\x92\x01Q\x92a'\xECV[\x92\x90\x91\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x91\x81\x80\x86\x80\t\x96\x81\x80\x80\x8A\x81\x80\x80\x80\x8A\x80\t\x80\t\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC\t\x81\x80\x88\x80\t`\x03\t\x08\x94\t`\x04\t\x91\x81\x80\x80\x80\x80\x87`\x02\t\x81\x03\x81\x86\x80\t\x08\x9C\x80\t`\x08\t\x81\x03\x93\x8B\x82\x03\x90\x08\x90\t\x08\x94\t`\x02\t\x90V[\x91\x93\x90\x92\x93_\x94_\x94_\x94`@\x81\x01Q\x90\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x80\t\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x85\x80\t\x92\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x87\x86\t` \x85\x01Q\t\x91\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x86\x81\x86\x81\x03\x81\x8D\x81\x89\x89\t\x90\t\x08\x96Q\t\x91\x81\x83\x81\x03\x91\x89\t\x08\x90\x81\x15\x85\x15\x16\x94\x85_\x14a)mWPPPPP`\x01\x14a(\xCFW[PPPPV[\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x80\x80\x9AP\x86\x99P\x80\x97\x98P\x80\x96\x93\x81\x80\x80\x87\x81\x99\x98\t\x9D\x83\x8F\x94\t\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC\t\x81\x80\x88\x80\t`\x03\t\x08\x94\t`\x04\t\x91\x81\x80\x80\x80\x80\x87`\x02\t\x81\x03\x81\x86\x80\t\x08\x9C\x80\t`\x08\t\x81\x03\x93\x8B\x82\x03\x90\x08\x90\t\x08\x94\t`\x02\t\x90_\x80\x80\x80a(\xC9V[\x92\x9BP\x93P\x96P\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x80\x80\x80\x80\x80\x9C\x9DP\x80\x9A\x99P\x80\x98P\x80\x96\x9FP\x8B\x80\t\x80\x97\t\x95\x8A\t\x81\x80\x87`\x02\t\x81\x03\x81\x83\x81\x03\x81\x88\x80\t\x08\x08\x9D\t\x81\x03\x93\x8C\x82\x03\x90\x08\x90\t\x08\x95\t\x90\t\x90_\x80\x80\x80a(\xC9V[\x92\x91\x80\x15a*\x8EW_`\xC0` \x92`@Q\x90\x84\x82R\x84\x80\x83\x01R\x84`@\x83\x01R``\x82\x01R\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFD`\x80\x82\x01R\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF`\xA0\x82\x01R`\x05Z\xFA\x90_Q\x91\x15a%\xE0W\x7F\xFF\xFF\xFF\xFF\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x81\x80\x82\x81\x96\t\x80\x97\t\x95\t\x90\t\x90V[PP\x90P_\x90_\x90V\xFE\xA1dsolcC\0\x08&\0\n\xF0\xC5~\x16\x84\r\xF0@\xF1P\x88\xDC/\x81\xFE9\x1C9#\xBE\xC7>#\xA9f.\xFC\x9C\"\x9Cj\0",
    );
    /// The runtime bytecode of the contract, as deployed on the network.
    ///
    /// ```text
    ///0x60808060405260033611610011575f80fd5b5f3560e01c9081633a4741bd14610124575080635d9df0c41461010b5763b8b3617e1461003c575f80fd5b346101075760206100e961005861005236610190565b9061043a565b30907f000000000000000000000000000000000000000000000000000000000000000073ffffffffffffffffffffffffffffffffffffffff926055926043926040519260388401526f5af43d82803e903d91602b57fd5bf3ff60248401526014830152733d602d80600a3d3981f3363d3d373d3d3d363d73825260588201526037600c820120607882015201201690565b73ffffffffffffffffffffffffffffffffffffffff60405191168152f35b5f80fd5b346101075760206100e961011e36610190565b90610295565b34610107575f7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffc3601126101075760209073ffffffffffffffffffffffffffffffffffffffff7f0000000000000000000000000000000000000000000000000000000000000000168152f35b7ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffc0161010081126101075760e0136101075760049060e43590565b90601f7fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe0910116810190811067ffffffffffffffff82111761020c57604052565b7f4e487b71000000000000000000000000000000000000000000000000000000005f52604160045260245ffd5b60e0909392919361029161010082019580358352602081013560208401526040810135604084015261027b606084016060830160208091803584520135910152565b60a0808401910160208091803584520135910152565b0152565b9190916102a2838261043a565b7f000000000000000000000000000000000000000000000000000000000000000061033730838373ffffffffffffffffffffffffffffffffffffffff926055926043926040519260388401526f5af43d82803e903d91602b57fd5bf3ff60248401526014830152733d602d80600a3d3981f3363d3d373d3d3d363d73825260588201526037600c820120607882015201201690565b803b610433575080763d602d80600a3d3981f3363d3d373d3d3d363d7300000062ffffff6e5af43d82803e903d91602b57fd5bf39360881c16175f5260781b17602052603760095ff59073ffffffffffffffffffffffffffffffffffffffff821691821561040b5793823b15610107576103e3925f92836040518096819582947f357f535800000000000000000000000000000000000000000000000000000000845260048401610239565b03925af18015610400576103f45750565b5f6103fe916101cb565b565b6040513d5f823e3d90fd5b7fb06ebf3d000000000000000000000000000000000000000000000000000000005f5260045ffd5b9450505050565b9061047f61045391604051928391602083019586610239565b037fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffe081018352826101cb565b5190209056fea164736f6c6343000826000a
    /// ```
    #[rustfmt::skip]
    #[allow(clippy::all)]
    pub static DEPLOYED_BYTECODE: alloy_sol_types::private::Bytes = alloy_sol_types::private::Bytes::from_static(
        b"`\x80\x80`@R`\x036\x11a\0\x11W_\x80\xFD[_5`\xE0\x1C\x90\x81c:GA\xBD\x14a\x01$WP\x80c]\x9D\xF0\xC4\x14a\x01\x0BWc\xB8\xB3a~\x14a\0<W_\x80\xFD[4a\x01\x07W` a\0\xE9a\0Xa\0R6a\x01\x90V[\x90a\x04:V[0\x90\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x92`U\x92`C\x92`@Q\x92`8\x84\x01RoZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\xFF`$\x84\x01R`\x14\x83\x01Rs=`-\x80`\n=9\x81\xF36==7===6=s\x82R`X\x82\x01R`7`\x0C\x82\x01 `x\x82\x01R\x01 \x16\x90V[s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF`@Q\x91\x16\x81R\xF3[_\x80\xFD[4a\x01\x07W` a\0\xE9a\x01\x1E6a\x01\x90V[\x90a\x02\x95V[4a\x01\x07W_\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC6\x01\x12a\x01\x07W` \x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x16\x81R\xF3[\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFC\x01a\x01\0\x81\x12a\x01\x07W`\xE0\x13a\x01\x07W`\x04\x90`\xE45\x90V[\x90`\x1F\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xE0\x91\x01\x16\x81\x01\x90\x81\x10g\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x11\x17a\x02\x0CW`@RV[\x7FNH{q\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`A`\x04R`$_\xFD[`\xE0\x90\x93\x92\x91\x93a\x02\x91a\x01\0\x82\x01\x95\x805\x83R` \x81\x015` \x84\x01R`@\x81\x015`@\x84\x01Ra\x02{``\x84\x01``\x83\x01` \x80\x91\x805\x84R\x015\x91\x01RV[`\xA0\x80\x84\x01\x91\x01` \x80\x91\x805\x84R\x015\x91\x01RV[\x01RV[\x91\x90\x91a\x02\xA2\x83\x82a\x04:V[\x7F\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0a\x0370\x83\x83s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x92`U\x92`C\x92`@Q\x92`8\x84\x01RoZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\xFF`$\x84\x01R`\x14\x83\x01Rs=`-\x80`\n=9\x81\xF36==7===6=s\x82R`X\x82\x01R`7`\x0C\x82\x01 `x\x82\x01R\x01 \x16\x90V[\x80;a\x043WP\x80v=`-\x80`\n=9\x81\xF36==7===6=s\0\0\0b\xFF\xFF\xFFnZ\xF4=\x82\x80>\x90=\x91`+W\xFD[\xF3\x93`\x88\x1C\x16\x17_R`x\x1B\x17` R`7`\t_\xF5\x90s\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\x82\x16\x91\x82\x15a\x04\x0BW\x93\x82;\x15a\x01\x07Wa\x03\xE3\x92_\x92\x83`@Q\x80\x96\x81\x95\x82\x94\x7F5\x7FSX\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x84R`\x04\x84\x01a\x029V[\x03\x92Z\xF1\x80\x15a\x04\0Wa\x03\xF4WPV[_a\x03\xFE\x91a\x01\xCBV[V[`@Q=_\x82>=\x90\xFD[\x7F\xB0n\xBF=\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0_R`\x04_\xFD[\x94PPPPV[\x90a\x04\x7Fa\x04S\x91`@Q\x92\x83\x91` \x83\x01\x95\x86a\x029V[\x03\x7F\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xE0\x81\x01\x83R\x82a\x01\xCBV[Q\x90 \x90V\xFE\xA1dsolcC\0\x08&\0\n",
    );
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**Custom error with signature `FailedDeployment()` and selector `0xb06ebf3d`.
```solidity
error FailedDeployment();
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct FailedDeployment;
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        #[doc(hidden)]
        #[allow(dead_code)]
        type UnderlyingSolTuple<'a> = ();
        #[doc(hidden)]
        type UnderlyingRustTuple<'a> = ();
        #[cfg(test)]
        #[allow(dead_code, unreachable_patterns)]
        fn _type_assertion(
            _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
        ) {
            match _t {
                alloy_sol_types::private::AssertTypeEq::<
                    <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                >(_) => {}
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<FailedDeployment> for UnderlyingRustTuple<'_> {
            fn from(value: FailedDeployment) -> Self {
                ()
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<UnderlyingRustTuple<'_>> for FailedDeployment {
            fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                Self
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolError for FailedDeployment {
            type Parameters<'a> = UnderlyingSolTuple<'a>;
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SIGNATURE: &'static str = "FailedDeployment()";
            const SELECTOR: [u8; 4] = [176u8, 110u8, 191u8, 61u8];
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                ()
            }
            #[inline]
            fn abi_decode_raw_validate(data: &[u8]) -> alloy_sol_types::Result<Self> {
                Self::abi_decode_raw_with_config(
                    data,
                    alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
                )
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**Custom error with signature `InsufficientBalance(uint256,uint256)` and selector `0xcf479181`.
```solidity
error InsufficientBalance(uint256 balance, uint256 needed);
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct InsufficientBalance {
        #[allow(missing_docs)]
        pub balance: alloy::sol_types::private::primitives::aliases::U256,
        #[allow(missing_docs)]
        pub needed: alloy::sol_types::private::primitives::aliases::U256,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        #[doc(hidden)]
        #[allow(dead_code)]
        type UnderlyingSolTuple<'a> = (
            alloy::sol_types::sol_data::Uint<256>,
            alloy::sol_types::sol_data::Uint<256>,
        );
        #[doc(hidden)]
        type UnderlyingRustTuple<'a> = (
            alloy::sol_types::private::primitives::aliases::U256,
            alloy::sol_types::private::primitives::aliases::U256,
        );
        #[cfg(test)]
        #[allow(dead_code, unreachable_patterns)]
        fn _type_assertion(
            _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
        ) {
            match _t {
                alloy_sol_types::private::AssertTypeEq::<
                    <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                >(_) => {}
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<InsufficientBalance> for UnderlyingRustTuple<'_> {
            fn from(value: InsufficientBalance) -> Self {
                (value.balance, value.needed)
            }
        }
        #[automatically_derived]
        #[doc(hidden)]
        impl ::core::convert::From<UnderlyingRustTuple<'_>> for InsufficientBalance {
            fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                Self {
                    balance: tuple.0,
                    needed: tuple.1,
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolError for InsufficientBalance {
            type Parameters<'a> = UnderlyingSolTuple<'a>;
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SIGNATURE: &'static str = "InsufficientBalance(uint256,uint256)";
            const SELECTOR: [u8; 4] = [207u8, 71u8, 145u8, 129u8];
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                (
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::tokenize(&self.balance),
                    <alloy::sol_types::sol_data::Uint<
                        256,
                    > as alloy_sol_types::SolType>::tokenize(&self.needed),
                )
            }
            #[inline]
            fn abi_decode_raw_validate(data: &[u8]) -> alloy_sol_types::Result<Self> {
                Self::abi_decode_raw_with_config(
                    data,
                    alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
                )
            }
        }
    };
    /**Constructor`.
```solidity
constructor();
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct constructorCall {}
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = ();
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = ();
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<constructorCall> for UnderlyingRustTuple<'_> {
                fn from(value: constructorCall) -> Self {
                    ()
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for constructorCall {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self {}
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolConstructor for constructorCall {
            type Parameters<'a> = ();
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                ()
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**Function with signature `IMPLEMENTATION()` and selector `0x3a4741bd`.
```solidity
function IMPLEMENTATION() external view returns (address);
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct IMPLEMENTATIONCall;
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    ///Container type for the return parameters of the [`IMPLEMENTATION()`](IMPLEMENTATIONCall) function.
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct IMPLEMENTATIONReturn {
        #[allow(missing_docs)]
        pub _0: alloy::sol_types::private::Address,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = ();
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = ();
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<IMPLEMENTATIONCall> for UnderlyingRustTuple<'_> {
                fn from(value: IMPLEMENTATIONCall) -> Self {
                    ()
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for IMPLEMENTATIONCall {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self
                }
            }
        }
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = (alloy::sol_types::sol_data::Address,);
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = (alloy::sol_types::private::Address,);
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<IMPLEMENTATIONReturn>
            for UnderlyingRustTuple<'_> {
                fn from(value: IMPLEMENTATIONReturn) -> Self {
                    (value._0,)
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>>
            for IMPLEMENTATIONReturn {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self { _0: tuple.0 }
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolCall for IMPLEMENTATIONCall {
            type Parameters<'a> = ();
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            type Return = alloy::sol_types::private::Address;
            type ReturnTuple<'a> = (alloy::sol_types::sol_data::Address,);
            type ReturnToken<'a> = <Self::ReturnTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SIGNATURE: &'static str = "IMPLEMENTATION()";
            const SELECTOR: [u8; 4] = [58u8, 71u8, 65u8, 189u8];
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                ()
            }
            #[inline]
            fn tokenize_returns(ret: &Self::Return) -> Self::ReturnToken<'_> {
                (
                    <alloy::sol_types::sol_data::Address as alloy_sol_types::SolType>::tokenize(
                        ret,
                    ),
                )
            }
            #[inline]
            fn abi_decode_returns(data: &[u8]) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence(data)
                    .map(|r| {
                        let r: IMPLEMENTATIONReturn = r.into();
                        r._0
                    })
            }
            #[inline]
            fn abi_decode_returns_with_config(
                data: &[u8],
                config: alloy_sol_types::abi::AbiDecoderConfig,
            ) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence_with_config(
                        data,
                        config,
                    )
                    .map(|r| {
                        let r: IMPLEMENTATIONReturn = r.into();
                        r._0
                    })
            }
            #[inline]
            fn abi_decode_returns_validate(
                data: &[u8],
            ) -> alloy_sol_types::Result<Self::Return> {
                Self::abi_decode_returns_with_config(
                    data,
                    alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
                )
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**Function with signature `createAccount(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)` and selector `0x5d9df0c4`.
```solidity
function createAccount(IP256Account.ExternalIdentity memory externalIdentity, bytes32 nextKeyDigest) external returns (address account);
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct createAccountCall {
        #[allow(missing_docs)]
        pub externalIdentity: <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
        #[allow(missing_docs)]
        pub nextKeyDigest: alloy::sol_types::private::FixedBytes<32>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    ///Container type for the return parameters of the [`createAccount(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)`](createAccountCall) function.
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct createAccountReturn {
        #[allow(missing_docs)]
        pub account: alloy::sol_types::private::Address,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = (
                IP256Account::ExternalIdentity,
                alloy::sol_types::sol_data::FixedBytes<32>,
            );
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = (
                <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
                alloy::sol_types::private::FixedBytes<32>,
            );
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<createAccountCall> for UnderlyingRustTuple<'_> {
                fn from(value: createAccountCall) -> Self {
                    (value.externalIdentity, value.nextKeyDigest)
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for createAccountCall {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self {
                        externalIdentity: tuple.0,
                        nextKeyDigest: tuple.1,
                    }
                }
            }
        }
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = (alloy::sol_types::sol_data::Address,);
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = (alloy::sol_types::private::Address,);
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<createAccountReturn> for UnderlyingRustTuple<'_> {
                fn from(value: createAccountReturn) -> Self {
                    (value.account,)
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for createAccountReturn {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self { account: tuple.0 }
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolCall for createAccountCall {
            type Parameters<'a> = (
                IP256Account::ExternalIdentity,
                alloy::sol_types::sol_data::FixedBytes<32>,
            );
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            type Return = alloy::sol_types::private::Address;
            type ReturnTuple<'a> = (alloy::sol_types::sol_data::Address,);
            type ReturnToken<'a> = <Self::ReturnTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SIGNATURE: &'static str = "createAccount(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)";
            const SELECTOR: [u8; 4] = [93u8, 157u8, 240u8, 196u8];
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                (
                    <IP256Account::ExternalIdentity as alloy_sol_types::SolType>::tokenize(
                        &self.externalIdentity,
                    ),
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::tokenize(&self.nextKeyDigest),
                )
            }
            #[inline]
            fn tokenize_returns(ret: &Self::Return) -> Self::ReturnToken<'_> {
                (
                    <alloy::sol_types::sol_data::Address as alloy_sol_types::SolType>::tokenize(
                        ret,
                    ),
                )
            }
            #[inline]
            fn abi_decode_returns(data: &[u8]) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence(data)
                    .map(|r| {
                        let r: createAccountReturn = r.into();
                        r.account
                    })
            }
            #[inline]
            fn abi_decode_returns_with_config(
                data: &[u8],
                config: alloy_sol_types::abi::AbiDecoderConfig,
            ) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence_with_config(
                        data,
                        config,
                    )
                    .map(|r| {
                        let r: createAccountReturn = r.into();
                        r.account
                    })
            }
            #[inline]
            fn abi_decode_returns_validate(
                data: &[u8],
            ) -> alloy_sol_types::Result<Self::Return> {
                Self::abi_decode_returns_with_config(
                    data,
                    alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
                )
            }
        }
    };
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    /**Function with signature `getAddress(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)` and selector `0xb8b3617e`.
```solidity
function getAddress(IP256Account.ExternalIdentity memory externalIdentity, bytes32 nextKeyDigest) external view returns (address account);
```*/
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct getAddressCall {
        #[allow(missing_docs)]
        pub externalIdentity: <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
        #[allow(missing_docs)]
        pub nextKeyDigest: alloy::sol_types::private::FixedBytes<32>,
    }
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Default, Debug, PartialEq, Eq, Hash)]
    ///Container type for the return parameters of the [`getAddress(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)`](getAddressCall) function.
    #[allow(non_camel_case_types, non_snake_case, clippy::pub_underscore_fields)]
    #[derive(Clone)]
    pub struct getAddressReturn {
        #[allow(missing_docs)]
        pub account: alloy::sol_types::private::Address,
    }
    #[allow(
        non_camel_case_types,
        non_snake_case,
        clippy::pub_underscore_fields,
        clippy::style
    )]
    const _: () = {
        use alloy::sol_types as alloy_sol_types;
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = (
                IP256Account::ExternalIdentity,
                alloy::sol_types::sol_data::FixedBytes<32>,
            );
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = (
                <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
                alloy::sol_types::private::FixedBytes<32>,
            );
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<getAddressCall> for UnderlyingRustTuple<'_> {
                fn from(value: getAddressCall) -> Self {
                    (value.externalIdentity, value.nextKeyDigest)
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for getAddressCall {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self {
                        externalIdentity: tuple.0,
                        nextKeyDigest: tuple.1,
                    }
                }
            }
        }
        {
            #[doc(hidden)]
            #[allow(dead_code)]
            type UnderlyingSolTuple<'a> = (alloy::sol_types::sol_data::Address,);
            #[doc(hidden)]
            type UnderlyingRustTuple<'a> = (alloy::sol_types::private::Address,);
            #[cfg(test)]
            #[allow(dead_code, unreachable_patterns)]
            fn _type_assertion(
                _t: alloy_sol_types::private::AssertTypeEq<UnderlyingRustTuple>,
            ) {
                match _t {
                    alloy_sol_types::private::AssertTypeEq::<
                        <UnderlyingSolTuple as alloy_sol_types::SolType>::RustType,
                    >(_) => {}
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<getAddressReturn> for UnderlyingRustTuple<'_> {
                fn from(value: getAddressReturn) -> Self {
                    (value.account,)
                }
            }
            #[automatically_derived]
            #[doc(hidden)]
            impl ::core::convert::From<UnderlyingRustTuple<'_>> for getAddressReturn {
                fn from(tuple: UnderlyingRustTuple<'_>) -> Self {
                    Self { account: tuple.0 }
                }
            }
        }
        #[automatically_derived]
        impl alloy_sol_types::SolCall for getAddressCall {
            type Parameters<'a> = (
                IP256Account::ExternalIdentity,
                alloy::sol_types::sol_data::FixedBytes<32>,
            );
            type Token<'a> = <Self::Parameters<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            type Return = alloy::sol_types::private::Address;
            type ReturnTuple<'a> = (alloy::sol_types::sol_data::Address,);
            type ReturnToken<'a> = <Self::ReturnTuple<
                'a,
            > as alloy_sol_types::SolType>::Token<'a>;
            const SIGNATURE: &'static str = "getAddress(((bytes32,bytes32),bytes32,(uint256,uint256),(uint256,uint256)),bytes32)";
            const SELECTOR: [u8; 4] = [184u8, 179u8, 97u8, 126u8];
            #[inline]
            fn new<'a>(
                tuple: <Self::Parameters<'a> as alloy_sol_types::SolType>::RustType,
            ) -> Self {
                tuple.into()
            }
            #[inline]
            fn tokenize(&self) -> Self::Token<'_> {
                (
                    <IP256Account::ExternalIdentity as alloy_sol_types::SolType>::tokenize(
                        &self.externalIdentity,
                    ),
                    <alloy::sol_types::sol_data::FixedBytes<
                        32,
                    > as alloy_sol_types::SolType>::tokenize(&self.nextKeyDigest),
                )
            }
            #[inline]
            fn tokenize_returns(ret: &Self::Return) -> Self::ReturnToken<'_> {
                (
                    <alloy::sol_types::sol_data::Address as alloy_sol_types::SolType>::tokenize(
                        ret,
                    ),
                )
            }
            #[inline]
            fn abi_decode_returns(data: &[u8]) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence(data)
                    .map(|r| {
                        let r: getAddressReturn = r.into();
                        r.account
                    })
            }
            #[inline]
            fn abi_decode_returns_with_config(
                data: &[u8],
                config: alloy_sol_types::abi::AbiDecoderConfig,
            ) -> alloy_sol_types::Result<Self::Return> {
                <Self::ReturnTuple<
                    '_,
                > as alloy_sol_types::SolType>::abi_decode_sequence_with_config(
                        data,
                        config,
                    )
                    .map(|r| {
                        let r: getAddressReturn = r.into();
                        r.account
                    })
            }
            #[inline]
            fn abi_decode_returns_validate(
                data: &[u8],
            ) -> alloy_sol_types::Result<Self::Return> {
                Self::abi_decode_returns_with_config(
                    data,
                    alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
                )
            }
        }
    };
    ///Container for all the [`P256AccountFactory`](self) function calls.
    #[derive(Clone)]
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub enum P256AccountFactoryCalls {
        #[allow(missing_docs)]
        IMPLEMENTATION(IMPLEMENTATIONCall),
        #[allow(missing_docs)]
        createAccount(createAccountCall),
        #[allow(missing_docs)]
        getAddress(getAddressCall),
    }
    impl P256AccountFactoryCalls {
        /// All the selectors of this enum.
        ///
        /// Note that the selectors might not be in the same order as the variants.
        /// No guarantees are made about the order of the selectors.
        ///
        /// Prefer using `SolInterface` methods instead.
        pub const SELECTORS: &'static [[u8; 4usize]] = &[
            [58u8, 71u8, 65u8, 189u8],
            [93u8, 157u8, 240u8, 196u8],
            [184u8, 179u8, 97u8, 126u8],
        ];
        /// The names of the variants in the same order as `SELECTORS`.
        pub const VARIANT_NAMES: &'static [&'static str] = &[
            ::core::stringify!(IMPLEMENTATION),
            ::core::stringify!(createAccount),
            ::core::stringify!(getAddress),
        ];
        /// The signatures in the same order as `SELECTORS`.
        pub const SIGNATURES: &'static [&'static str] = &[
            <IMPLEMENTATIONCall as alloy_sol_types::SolCall>::SIGNATURE,
            <createAccountCall as alloy_sol_types::SolCall>::SIGNATURE,
            <getAddressCall as alloy_sol_types::SolCall>::SIGNATURE,
        ];
        /// Returns the signature for the given selector, if known.
        #[inline]
        pub fn signature_by_selector(
            selector: [u8; 4usize],
        ) -> ::core::option::Option<&'static str> {
            match Self::SELECTORS.binary_search(&selector) {
                ::core::result::Result::Ok(idx) => {
                    ::core::option::Option::Some(Self::SIGNATURES[idx])
                }
                ::core::result::Result::Err(_) => ::core::option::Option::None,
            }
        }
        /// Returns the enum variant name for the given selector, if known.
        #[inline]
        pub fn name_by_selector(
            selector: [u8; 4usize],
        ) -> ::core::option::Option<&'static str> {
            let sig = Self::signature_by_selector(selector)?;
            sig.split_once('(').map(|(name, _)| name)
        }
    }
    #[automatically_derived]
    impl alloy_sol_types::SolInterface for P256AccountFactoryCalls {
        const NAME: &'static str = "P256AccountFactoryCalls";
        const MIN_DATA_LENGTH: usize = 0usize;
        const COUNT: usize = 3usize;
        #[inline]
        fn selector(&self) -> [u8; 4] {
            match self {
                Self::IMPLEMENTATION(_) => {
                    <IMPLEMENTATIONCall as alloy_sol_types::SolCall>::SELECTOR
                }
                Self::createAccount(_) => {
                    <createAccountCall as alloy_sol_types::SolCall>::SELECTOR
                }
                Self::getAddress(_) => {
                    <getAddressCall as alloy_sol_types::SolCall>::SELECTOR
                }
            }
        }
        #[inline]
        fn selector_at(i: usize) -> ::core::option::Option<[u8; 4]> {
            Self::SELECTORS.get(i).copied()
        }
        #[inline]
        fn valid_selector(selector: [u8; 4]) -> bool {
            Self::SELECTORS.binary_search(&selector).is_ok()
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw(
            selector: [u8; 4],
            data: &[u8],
        ) -> alloy_sol_types::Result<Self> {
            Self::abi_decode_raw_with_config(
                selector,
                data,
                alloy_sol_types::abi::AbiDecoderConfig::default(),
            )
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw_with_config(
            selector: [u8; 4],
            data: &[u8],
            config: alloy_sol_types::abi::AbiDecoderConfig,
        ) -> alloy_sol_types::Result<Self> {
            static DECODE_SHIMS: &[fn(
                &[u8],
                alloy_sol_types::abi::AbiDecoderConfig,
            ) -> alloy_sol_types::Result<P256AccountFactoryCalls>] = &[
                {
                    fn IMPLEMENTATION(
                        data: &[u8],
                        config: alloy_sol_types::abi::AbiDecoderConfig,
                    ) -> alloy_sol_types::Result<P256AccountFactoryCalls> {
                        <IMPLEMENTATIONCall as alloy_sol_types::SolCall>::abi_decode_raw_with_config(
                                data,
                                config,
                            )
                            .map(P256AccountFactoryCalls::IMPLEMENTATION)
                    }
                    IMPLEMENTATION
                },
                {
                    fn createAccount(
                        data: &[u8],
                        config: alloy_sol_types::abi::AbiDecoderConfig,
                    ) -> alloy_sol_types::Result<P256AccountFactoryCalls> {
                        <createAccountCall as alloy_sol_types::SolCall>::abi_decode_raw_with_config(
                                data,
                                config,
                            )
                            .map(P256AccountFactoryCalls::createAccount)
                    }
                    createAccount
                },
                {
                    fn getAddress(
                        data: &[u8],
                        config: alloy_sol_types::abi::AbiDecoderConfig,
                    ) -> alloy_sol_types::Result<P256AccountFactoryCalls> {
                        <getAddressCall as alloy_sol_types::SolCall>::abi_decode_raw_with_config(
                                data,
                                config,
                            )
                            .map(P256AccountFactoryCalls::getAddress)
                    }
                    getAddress
                },
            ];
            let Ok(idx) = Self::SELECTORS.binary_search(&selector) else {
                return Err(
                    alloy_sol_types::Error::unknown_selector(
                        <Self as alloy_sol_types::SolInterface>::NAME,
                        selector,
                    ),
                );
            };
            DECODE_SHIMS[idx](data, config)
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw_validate(
            selector: [u8; 4],
            data: &[u8],
        ) -> alloy_sol_types::Result<Self> {
            Self::abi_decode_raw_with_config(
                selector,
                data,
                alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
            )
        }
        #[inline]
        fn abi_encoded_size(&self) -> usize {
            match self {
                Self::IMPLEMENTATION(inner) => {
                    <IMPLEMENTATIONCall as alloy_sol_types::SolCall>::abi_encoded_size(
                        inner,
                    )
                }
                Self::createAccount(inner) => {
                    <createAccountCall as alloy_sol_types::SolCall>::abi_encoded_size(
                        inner,
                    )
                }
                Self::getAddress(inner) => {
                    <getAddressCall as alloy_sol_types::SolCall>::abi_encoded_size(inner)
                }
            }
        }
        #[inline]
        fn abi_encode_raw(&self, out: &mut alloy_sol_types::private::Vec<u8>) {
            match self {
                Self::IMPLEMENTATION(inner) => {
                    <IMPLEMENTATIONCall as alloy_sol_types::SolCall>::abi_encode_raw(
                        inner,
                        out,
                    )
                }
                Self::createAccount(inner) => {
                    <createAccountCall as alloy_sol_types::SolCall>::abi_encode_raw(
                        inner,
                        out,
                    )
                }
                Self::getAddress(inner) => {
                    <getAddressCall as alloy_sol_types::SolCall>::abi_encode_raw(
                        inner,
                        out,
                    )
                }
            }
        }
    }
    ///Container for all the [`P256AccountFactory`](self) custom errors.
    #[derive(Clone)]
    #[derive(serde::Serialize, serde::Deserialize)]
    #[derive(Debug, PartialEq, Eq, Hash)]
    pub enum P256AccountFactoryErrors {
        #[allow(missing_docs)]
        FailedDeployment(FailedDeployment),
        #[allow(missing_docs)]
        InsufficientBalance(InsufficientBalance),
    }
    impl P256AccountFactoryErrors {
        /// All the selectors of this enum.
        ///
        /// Note that the selectors might not be in the same order as the variants.
        /// No guarantees are made about the order of the selectors.
        ///
        /// Prefer using `SolInterface` methods instead.
        pub const SELECTORS: &'static [[u8; 4usize]] = &[
            [176u8, 110u8, 191u8, 61u8],
            [207u8, 71u8, 145u8, 129u8],
        ];
        /// The names of the variants in the same order as `SELECTORS`.
        pub const VARIANT_NAMES: &'static [&'static str] = &[
            ::core::stringify!(FailedDeployment),
            ::core::stringify!(InsufficientBalance),
        ];
        /// The signatures in the same order as `SELECTORS`.
        pub const SIGNATURES: &'static [&'static str] = &[
            <FailedDeployment as alloy_sol_types::SolError>::SIGNATURE,
            <InsufficientBalance as alloy_sol_types::SolError>::SIGNATURE,
        ];
        /// Returns the signature for the given selector, if known.
        #[inline]
        pub fn signature_by_selector(
            selector: [u8; 4usize],
        ) -> ::core::option::Option<&'static str> {
            match Self::SELECTORS.binary_search(&selector) {
                ::core::result::Result::Ok(idx) => {
                    ::core::option::Option::Some(Self::SIGNATURES[idx])
                }
                ::core::result::Result::Err(_) => ::core::option::Option::None,
            }
        }
        /// Returns the enum variant name for the given selector, if known.
        #[inline]
        pub fn name_by_selector(
            selector: [u8; 4usize],
        ) -> ::core::option::Option<&'static str> {
            let sig = Self::signature_by_selector(selector)?;
            sig.split_once('(').map(|(name, _)| name)
        }
    }
    #[automatically_derived]
    impl alloy_sol_types::SolInterface for P256AccountFactoryErrors {
        const NAME: &'static str = "P256AccountFactoryErrors";
        const MIN_DATA_LENGTH: usize = 0usize;
        const COUNT: usize = 2usize;
        #[inline]
        fn selector(&self) -> [u8; 4] {
            match self {
                Self::FailedDeployment(_) => {
                    <FailedDeployment as alloy_sol_types::SolError>::SELECTOR
                }
                Self::InsufficientBalance(_) => {
                    <InsufficientBalance as alloy_sol_types::SolError>::SELECTOR
                }
            }
        }
        #[inline]
        fn selector_at(i: usize) -> ::core::option::Option<[u8; 4]> {
            Self::SELECTORS.get(i).copied()
        }
        #[inline]
        fn valid_selector(selector: [u8; 4]) -> bool {
            Self::SELECTORS.binary_search(&selector).is_ok()
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw(
            selector: [u8; 4],
            data: &[u8],
        ) -> alloy_sol_types::Result<Self> {
            Self::abi_decode_raw_with_config(
                selector,
                data,
                alloy_sol_types::abi::AbiDecoderConfig::default(),
            )
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw_with_config(
            selector: [u8; 4],
            data: &[u8],
            config: alloy_sol_types::abi::AbiDecoderConfig,
        ) -> alloy_sol_types::Result<Self> {
            static DECODE_SHIMS: &[fn(
                &[u8],
                alloy_sol_types::abi::AbiDecoderConfig,
            ) -> alloy_sol_types::Result<P256AccountFactoryErrors>] = &[
                {
                    fn FailedDeployment(
                        data: &[u8],
                        config: alloy_sol_types::abi::AbiDecoderConfig,
                    ) -> alloy_sol_types::Result<P256AccountFactoryErrors> {
                        <FailedDeployment as alloy_sol_types::SolError>::abi_decode_raw_with_config(
                                data,
                                config,
                            )
                            .map(P256AccountFactoryErrors::FailedDeployment)
                    }
                    FailedDeployment
                },
                {
                    fn InsufficientBalance(
                        data: &[u8],
                        config: alloy_sol_types::abi::AbiDecoderConfig,
                    ) -> alloy_sol_types::Result<P256AccountFactoryErrors> {
                        <InsufficientBalance as alloy_sol_types::SolError>::abi_decode_raw_with_config(
                                data,
                                config,
                            )
                            .map(P256AccountFactoryErrors::InsufficientBalance)
                    }
                    InsufficientBalance
                },
            ];
            let Ok(idx) = Self::SELECTORS.binary_search(&selector) else {
                return Err(
                    alloy_sol_types::Error::unknown_selector(
                        <Self as alloy_sol_types::SolInterface>::NAME,
                        selector,
                    ),
                );
            };
            DECODE_SHIMS[idx](data, config)
        }
        #[inline]
        #[allow(non_snake_case)]
        fn abi_decode_raw_validate(
            selector: [u8; 4],
            data: &[u8],
        ) -> alloy_sol_types::Result<Self> {
            Self::abi_decode_raw_with_config(
                selector,
                data,
                alloy_sol_types::abi::AbiDecoderConfig::new().validate(true),
            )
        }
        #[inline]
        fn abi_encoded_size(&self) -> usize {
            match self {
                Self::FailedDeployment(inner) => {
                    <FailedDeployment as alloy_sol_types::SolError>::abi_encoded_size(
                        inner,
                    )
                }
                Self::InsufficientBalance(inner) => {
                    <InsufficientBalance as alloy_sol_types::SolError>::abi_encoded_size(
                        inner,
                    )
                }
            }
        }
        #[inline]
        fn abi_encode_raw(&self, out: &mut alloy_sol_types::private::Vec<u8>) {
            match self {
                Self::FailedDeployment(inner) => {
                    <FailedDeployment as alloy_sol_types::SolError>::abi_encode_raw(
                        inner,
                        out,
                    )
                }
                Self::InsufficientBalance(inner) => {
                    <InsufficientBalance as alloy_sol_types::SolError>::abi_encode_raw(
                        inner,
                        out,
                    )
                }
            }
        }
    }
    #[automatically_derived]
    impl P256AccountFactoryErrors {
        /**Creates a [`FailedDeployment`] error.

```solidity
error FailedDeployment()
```*/
        #[inline]
        pub fn failed_deployment() -> Self {
            Self::FailedDeployment(FailedDeployment)
        }
        /**Creates a [`InsufficientBalance`] error.

```solidity
error InsufficientBalance(uint256,uint256)
```*/
        #[inline]
        pub fn insufficient_balance(
            balance: alloy::sol_types::private::primitives::aliases::U256,
            needed: alloy::sol_types::private::primitives::aliases::U256,
        ) -> Self {
            Self::InsufficientBalance(InsufficientBalance {
                balance: balance,
                needed: needed,
            })
        }
    }
    use alloy::contract as alloy_contract;
    /**Creates a new wrapper around an on-chain [`P256AccountFactory`](self) contract instance.

See the [wrapper's documentation](`P256AccountFactoryInstance`) for more details.*/
    #[inline]
    pub const fn new<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    >(
        address: alloy_sol_types::private::Address,
        __provider: P,
    ) -> P256AccountFactoryInstance<P, N> {
        P256AccountFactoryInstance::<P, N>::new(address, __provider)
    }
    /**Deploys this contract using the given `provider` and constructor arguments, if any.

Returns a new instance of the contract, if the deployment was successful.

For more fine-grained control over the deployment process, use [`deploy_builder`] instead.*/
    #[inline]
    pub fn deploy<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    >(
        __provider: P,
    ) -> impl ::core::future::Future<
        Output = alloy_contract::Result<P256AccountFactoryInstance<P, N>>,
    > {
        P256AccountFactoryInstance::<P, N>::deploy(__provider)
    }
    /**Creates a `RawCallBuilder` for deploying this contract using the given `provider`
and constructor arguments, if any.

This is a simple wrapper around creating a `RawCallBuilder` with the data set to
the bytecode concatenated with the constructor's ABI-encoded arguments.*/
    #[inline]
    pub fn deploy_builder<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    >(__provider: P) -> alloy_contract::RawCallBuilder<P, N> {
        P256AccountFactoryInstance::<P, N>::deploy_builder(__provider)
    }
    /**A [`P256AccountFactory`](self) instance.

Contains type-safe methods for interacting with an on-chain instance of the
[`P256AccountFactory`](self) contract located at a given `address`, using a given
provider `P`.

If the contract bytecode is available (see the [`sol!`](alloy_sol_types::sol!)
documentation on how to provide it), the `deploy` and `deploy_builder` methods can
be used to deploy a new instance of the contract.

See the [module-level documentation](self) for all the available methods.*/
    #[derive(Clone)]
    pub struct P256AccountFactoryInstance<P, N = alloy_contract::private::Ethereum> {
        address: alloy_sol_types::private::Address,
        provider: P,
        _network: ::core::marker::PhantomData<N>,
    }
    #[automatically_derived]
    impl<P, N> ::core::fmt::Debug for P256AccountFactoryInstance<P, N> {
        #[inline]
        fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
            f.debug_tuple("P256AccountFactoryInstance").field(&self.address).finish()
        }
    }
    /// Instantiation and getters/setters.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > P256AccountFactoryInstance<P, N> {
        /**Creates a new wrapper around an on-chain [`P256AccountFactory`](self) contract instance.

See the [wrapper's documentation](`P256AccountFactoryInstance`) for more details.*/
        #[inline]
        pub const fn new(
            address: alloy_sol_types::private::Address,
            __provider: P,
        ) -> Self {
            Self {
                address,
                provider: __provider,
                _network: ::core::marker::PhantomData,
            }
        }
        /**Deploys this contract using the given `provider` and constructor arguments, if any.

Returns a new instance of the contract, if the deployment was successful.

For more fine-grained control over the deployment process, use [`deploy_builder`] instead.*/
        #[inline]
        pub async fn deploy(
            __provider: P,
        ) -> alloy_contract::Result<P256AccountFactoryInstance<P, N>> {
            let call_builder = Self::deploy_builder(__provider);
            let contract_address = call_builder.deploy().await?;
            Ok(Self::new(contract_address, call_builder.provider))
        }
        /**Creates a `RawCallBuilder` for deploying this contract using the given `provider`
and constructor arguments, if any.

This is a simple wrapper around creating a `RawCallBuilder` with the data set to
the bytecode concatenated with the constructor's ABI-encoded arguments.*/
        #[inline]
        pub fn deploy_builder(__provider: P) -> alloy_contract::RawCallBuilder<P, N> {
            alloy_contract::RawCallBuilder::new_raw_deploy(
                __provider,
                ::core::clone::Clone::clone(&BYTECODE),
            )
        }
        /// Returns a reference to the address.
        #[inline]
        pub const fn address(&self) -> &alloy_sol_types::private::Address {
            &self.address
        }
        /// Sets the address.
        #[inline]
        pub fn set_address(&mut self, address: alloy_sol_types::private::Address) {
            self.address = address;
        }
        /// Sets the address and returns `self`.
        pub fn at(mut self, address: alloy_sol_types::private::Address) -> Self {
            self.set_address(address);
            self
        }
        /// Returns a reference to the provider.
        #[inline]
        pub const fn provider(&self) -> &P {
            &self.provider
        }
    }
    impl<P: ::core::clone::Clone, N> P256AccountFactoryInstance<&P, N> {
        /// Clones the provider and returns a new instance with the cloned provider.
        #[inline]
        pub fn with_cloned_provider(self) -> P256AccountFactoryInstance<P, N> {
            P256AccountFactoryInstance {
                address: self.address,
                provider: ::core::clone::Clone::clone(&self.provider),
                _network: ::core::marker::PhantomData,
            }
        }
    }
    /// Function calls.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > P256AccountFactoryInstance<P, N> {
        /// Creates a new call builder using this contract instance's provider and address.
        ///
        /// Note that the call can be any function call, not just those defined in this
        /// contract. Prefer using the other methods for building type-safe contract calls.
        pub fn call_builder<C: alloy_sol_types::SolCall>(
            &self,
            call: &C,
        ) -> alloy_contract::SolCallBuilder<&P, C, N> {
            alloy_contract::SolCallBuilder::new_sol(&self.provider, &self.address, call)
        }
        ///Creates a new call builder for the [`IMPLEMENTATION`] function.
        pub fn IMPLEMENTATION(
            &self,
        ) -> alloy_contract::SolCallBuilder<&P, IMPLEMENTATIONCall, N> {
            self.call_builder(&IMPLEMENTATIONCall)
        }
        ///Creates a new call builder for the [`createAccount`] function.
        pub fn createAccount(
            &self,
            externalIdentity: <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
            nextKeyDigest: alloy::sol_types::private::FixedBytes<32>,
        ) -> alloy_contract::SolCallBuilder<&P, createAccountCall, N> {
            self.call_builder(
                &createAccountCall {
                    externalIdentity,
                    nextKeyDigest,
                },
            )
        }
        ///Creates a new call builder for the [`getAddress`] function.
        pub fn getAddress(
            &self,
            externalIdentity: <IP256Account::ExternalIdentity as alloy::sol_types::SolType>::RustType,
            nextKeyDigest: alloy::sol_types::private::FixedBytes<32>,
        ) -> alloy_contract::SolCallBuilder<&P, getAddressCall, N> {
            self.call_builder(
                &getAddressCall {
                    externalIdentity,
                    nextKeyDigest,
                },
            )
        }
    }
    /// Event filters.
    impl<
        P: alloy_contract::private::Provider<N>,
        N: alloy_contract::private::Network,
    > P256AccountFactoryInstance<P, N> {
        /// Creates a new event filter using this contract instance's provider and address.
        ///
        /// Note that the type can be any event, not just those defined in this contract.
        /// Prefer using the other methods for building type-safe event filters.
        pub fn event_filter<E: alloy_sol_types::SolEvent>(
            &self,
        ) -> alloy_contract::Event<&P, E, N> {
            alloy_contract::Event::new_sol(&self.provider, &self.address)
        }
    }
}
