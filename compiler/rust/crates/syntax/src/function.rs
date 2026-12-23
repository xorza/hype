use crate::ast::Ast;
use crate::node::{Linkage, Node, NodeId, NodeList, Safety};
use crate::token::TokenId;

/// What a function and a test both are: a test takes no generic parameters, has a body, and is
/// neither `unsafe` nor `extern`.
#[derive(Debug, Clone, Copy)]
pub struct Function {
    pub attributes: NodeList,
    pub safety: Safety,
    pub linkage: Linkage,
    pub name: TokenId,
    pub params: NodeList,
    pub variadic: Option<TokenId>,
    pub ret: Option<NodeId>,
    pub from: NodeList,
    pub uses: NodeList,
    pub body: Option<NodeId>,
}

impl Ast {
    /// The function or the test `node` declares.
    pub fn function(&self, node: NodeId) -> Function {
        match self.node(node) {
            Node::Fn {
                attributes,
                safety,
                linkage,
                name,
                params,
                variadic,
                ret,
                from,
                uses,
                body,
                ..
            } => Function {
                attributes,
                safety,
                linkage,
                name,
                params,
                variadic,
                ret,
                from,
                uses,
                body,
            },
            Node::Test {
                attributes,
                name,
                params,
                ret,
                uses,
                body,
                ..
            } => Function {
                attributes,
                safety: Safety::Safe,
                linkage: Linkage::Own,
                name,
                params,
                variadic: None,
                ret,
                from: NodeList::EMPTY,
                uses,
                body: Some(body),
            },
            node => unreachable!("{node:?} is no function"),
        }
    }
}
