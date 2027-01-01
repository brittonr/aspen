pub(crate) struct ChoregraphHistoryAdapter;

impl super::choregraph::HistoryGraphPort for ChoregraphHistoryAdapter {
    fn new_graph(
        &self,
        limits: choregraph_history::model::Limits,
    ) -> Result<choregraph_history::dag::Graph, choregraph_history::model::Error> {
        choregraph_history::dag::Graph::new(limits)
    }
}
